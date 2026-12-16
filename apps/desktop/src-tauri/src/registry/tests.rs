use super::*;

fn value(path: &str) -> Request {
    Request {
        op: "set".into(),
        path: path.into(),
        name: "Scale".into(),
        kind: 4,
        data: "12".into(),
        ..Default::default()
    }
}
fn node(num: u32) -> Node {
    let mut node = Node::default();
    node.values
        .insert("Scale".into(), Data::parse(4, &num.to_string()).unwrap());
    node
}
const PATH: &str = r"HKCU\Software\Duskie\Preferences";
fn simple() -> Plan {
    let q = value(PATH);
    Plan::edit(
        &q,
        Scope::from_request(&q).unwrap(),
        Tree::from([(PATH.into(), node(1))]),
    )
    .unwrap()
}

#[test]
fn type_roundtrips_and_bounds() {
    for (k, s) in [
        (1, "Hello 世界"),
        (2, "%TEMP%"),
        (7, "one\ntwo"),
        (3, "00 AB FF"),
        (4, "4294967295"),
        (11, "18446744073709551615"),
    ] {
        assert!(!Data::parse(k, s).unwrap().show().is_empty());
    }
    for (k, s) in [
        (4, "4294967296"),
        (11, "-1"),
        (7, "a\n\nb"),
        (3, "0g"),
        (1, "hi\0"),
        (6, "x"),
    ] {
        assert!(Data::parse(k, s).is_err())
    }
}
#[test]
fn protections_apply_to_both_roots_and_every_child() {
    for p in [
        r"HKLM\SAM",
        r"HKCU\Software\Vendor\Credentials",
        r"HKCU\Software\Vendor\..\Data",
        r"HKLM\SECURITY\Policy",
        r"HKCU\Software\\Key",
        r"HKU\Software\Vendor\Key",
    ] {
        assert!(policy::path(p).is_err(), "{p}")
    }
    for p in [
        r"HKLM\SYSTEM\CurrentControlSet\Services\WinDefend",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
        r"HKLM\Software\Vendor\Recovery",
        r"HKCU\Software\Vendor\SecUrityTools",
    ] {
        assert!(Scope::from_request(&value(p)).is_err(), "{p}");
        let mut q = value(PATH);
        q.op = "move".into();
        q.to = p.into();
        assert!(Scope::from_request(&q).is_err());
    }
    let mut p = simple();
    p.scope.name = None;
    p.before.insert(format!(r"{PATH}\Nested\Secrets"), node(3));
    assert!(p.validate().is_err());
    let mut p = simple();
    p.after
        .get_mut(PATH)
        .unwrap()
        .values
        .insert("Password".into(), Data::parse(1, "x").unwrap());
    assert!(p.validate().is_err());
}
#[test]
fn service_tuning_cannot_disable_protection_or_change_startup() {
    let p = r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters";
    let v = Data::parse(4, "64").unwrap();
    assert!(policy::validate_data(p, "DefaultTTL", &v).is_ok());
    for n in [
        "Start",
        "ImagePath",
        "ServiceDll",
        "FailureActions",
        "Type",
        "DisableAntiSpyware",
    ] {
        assert!(policy::validate_data(p, n, &v).is_err())
    }
    assert!(policy::validate_data(p, "DefaultTTL", &Data::parse(4, "0").unwrap()).is_err());
}
#[test]
fn restore_preserves_new_data_and_requires_review_for_conflicts() {
    let p = simple();
    let mut current = Tree::from([(PATH.into(), node(99))]);
    let safe = p.restore(current.clone(), false).unwrap();
    assert_eq!(safe.after, current);
    assert_eq!(safe.conflicts.len(), 1);
    let reviewed = p.restore(current.clone(), true).unwrap();
    assert_eq!(reviewed.after, p.before);
    assert!(reviewed.overwrite);
    let mut branch = p;
    branch.scope.name = None;
    branch.after.clear();
    branch
        .before
        .get_mut(PATH)
        .unwrap()
        .values
        .insert("Restore".into(), Data::parse(1, "original").unwrap());
    current
        .get_mut(PATH)
        .unwrap()
        .values
        .insert("New".into(), Data::parse(1, "keep").unwrap());
    let merged = branch.restore(current, false).unwrap();
    let v = &merged.after[PATH].values;
    assert_eq!(v["Scale"].number(), Some(99));
    assert!(v.contains_key("New") && v.contains_key("Restore"));
}
#[test]
fn review_is_bound_single_use_and_expires() {
    let pending = || {
        Some(Pending {
            token: "exact".into(),
            plan: simple(),
            at: Instant::now(),
            source: None,
        })
    };
    let mut q = Request {
        token: "other".into(),
        ..Default::default()
    };
    let mut slot = pending();
    assert!(authorize(&mut slot, &q).is_err());
    assert!(slot.is_none());
    q.token = "exact".into();
    let mut slot = pending();
    slot.as_mut().unwrap().at -= Duration::from_secs(121);
    assert!(authorize(&mut slot, &q).is_err());
    let mut slot = pending();
    assert!(authorize(&mut slot, &q).is_ok());
    assert!(authorize(&mut slot, &q).is_err());
    let mut slot = pending();
    slot.as_mut().unwrap().plan.scope.name = None;
    assert!(authorize(&mut slot, &q).is_err());
}
#[cfg(windows)]
#[test]
fn encrypted_backup_integrity_expiry_and_pin() {
    let dir = std::env::temp_dir().join(Ulid::new().to_string());
    fs::create_dir(&dir).unwrap();
    let id = Ulid::new().to_string();
    let plan = simple();
    save(&dir, &id, &plan).unwrap();
    let file = dir.join(format!("{id}.backup"));
    let bytes = fs::read(&file).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("Scale"));
    assert_eq!(load(&dir, &id).unwrap().0, plan);
    assert!(load(&dir, "../").is_err());
    fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
    assert!(load(&dir, &id).is_err());
    fs::write(&file, bytes).unwrap();
    marker(&dir, &id, "pin").unwrap();
    cleanup(&dir, now() + LIFE + 1).unwrap();
    assert!(file.exists());
    remove(&dir, &id, "pin").unwrap();
    cleanup(&dir, now() + LIFE + 1).unwrap();
    assert!(!file.exists());
    remove(&dir, &id, "expired").unwrap();
    fs::remove_dir(dir).unwrap();
}
#[cfg(windows)]
#[test]
fn disposable_user_transaction_lifecycle() {
    transaction_lifecycle("HKCU");
}

#[cfg(windows)]
#[test]
#[ignore = "requires a disposable GitHub-hosted Windows runner"]
fn hosted_machine_transaction_lifecycle() {
    assert_eq!(
        std::env::var("RUNNER_ENVIRONMENT").unwrap(),
        "github-hosted"
    );
    assert_eq!(std::env::var("GITHUB_ACTIONS").unwrap(), "true");
    transaction_lifecycle("HKLM");
}

#[cfg(windows)]
fn transaction_lifecycle(root: &str) {
    use windows_sys::Win32::System::Registry::*;
    let hive = match root {
        "HKCU" => HKEY_CURRENT_USER,
        "HKLM" => HKEY_LOCAL_MACHINE,
        _ => unreachable!(),
    };
    struct Temp(String, HKEY);
    impl Drop for Temp {
        fn drop(&mut self) {
            let s: Vec<_> = self.0.encode_utf16().chain([0]).collect();
            unsafe {
                RegDeleteTreeW(self.1, s.as_ptr());
            }
        }
    }
    let key = format!(r"Software\DuskieTest{}", Ulid::new());
    let w: Vec<_> = key.encode_utf16().chain([0]).collect();
    let mut h = std::ptr::null_mut();
    let mut created = 0;
    assert_eq!(
        unsafe {
            RegCreateKeyExW(
                hive,
                w.as_ptr(),
                0,
                std::ptr::null(),
                0,
                KEY_READ | KEY_WRITE,
                std::ptr::null(),
                &mut h,
                &mut created,
            )
        },
        0
    );
    assert_eq!(created, REG_CREATED_NEW_KEY);
    unsafe {
        RegCloseKey(h);
    }
    let _temp = Temp(key.clone(), hive);
    let p = format!(r"{root}\{key}\Prefs");
    let edit = |q: &Request| {
        let scope = Scope::from_request(q).unwrap();
        let before = native::read(&scope, true).unwrap();
        let plan = Plan::edit(q, scope, before).unwrap();
        native::apply(&plan).unwrap();
        assert!(matches_result(
            &plan,
            &native::read(&plan.scope, true).unwrap()
        ));
        plan
    };
    let mut q = value(&p);
    q.op = "create".into();
    edit(&q);
    q.op = "set".into();
    let set = edit(&q);
    assert!(native::apply(&set).is_err());
    let rev = set
        .restore(native::read(&set.scope, true).unwrap(), false)
        .unwrap();
    native::apply(&rev).unwrap();
    edit(&q);
    let mut sub = value(&format!(r"{p}\Nested"));
    sub.op = "create".into();
    edit(&sub);
    sub.op = "set".into();
    edit(&sub);
    q.op = "move".into();
    q.to = format!(r"{root}\{key}\Moved");
    let moved = edit(&q);
    let undo = moved
        .restore(native::read(&moved.scope, true).unwrap(), false)
        .unwrap();
    native::apply(&undo).unwrap();
    q.op = "delete".into();
    edit(&q);

    let dir = std::env::temp_dir().join(Ulid::new().to_string());
    fs::create_dir(&dir).unwrap();
    let call = |r: Request| request(&dir, r);
    let approval = |preview: &Value| Request {
        op: "apply".into(),
        token: preview["token"].as_str().unwrap().into(),
        confirm: "CHANGE".into(),
        ..Default::default()
    };
    q.op = "create".into();
    let preview = call(q.clone()).unwrap();
    call(Request {
        op: "cancel".into(),
        token: approval(&preview).token,
        ..Default::default()
    })
    .unwrap();
    assert!(call(approval(&preview)).is_err());
    assert!(
        native::read(&Scope::from_request(&q).unwrap(), true)
            .unwrap()
            .is_empty()
    );
    let preview = call(q.clone()).unwrap();
    call(approval(&preview)).unwrap();
    assert!(call(approval(&preview)).is_err());
    let id = cleanup(&dir, now()).unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let undo = call(Request {
        op: "restore".into(),
        id: id.clone(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(undo["proposed"], "Key absent");
    call(approval(&undo)).unwrap();
    assert!(
        native::read(&Scope::from_request(&q).unwrap(), true)
            .unwrap()
            .is_empty()
    );
    for row in cleanup(&dir, now()).unwrap() {
        call(Request {
            op: "forget".into(),
            id: row["id"].as_str().unwrap().into(),
            confirm: "DELETE".into(),
            ..Default::default()
        })
        .unwrap();
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn model_receives_only_expected_preference_domains() {
    let private = Data::parse(1, r"C:\Users\Personal\private").unwrap();
    assert!(!filtered("HideFileExt", Some(&private)).contains("Personal"));
    assert!(!filtered("Password", Some(&private)).contains("Password"));
    assert!(!filtered("Hidden", Some(&Data::parse(4, "10005").unwrap())).contains("10005"));
    assert!(filtered("HideFileExt", Some(&Data::parse(4, "1").unwrap())).contains(" = 1"));
}
#[test]
fn shell_commands_cannot_reuse_generic_registry_approval() {
    for c in [
        r"reg.exe query HKCU",
        r"REG ADD HKLM",
        r"Get-ItemProperty HKCU:\Software",
        "Set-ItemProperty",
        r"powershell -enc example",
        "Set-Service X",
        "regedit.exe",
    ] {
        assert!(duskie_actions::requires_registry_review(c), "{c}");
    }
    assert!(!duskie_actions::requires_registry_review("git status"));
}

#[test]
fn preset_scope_and_model_values_agree() {
    for &(name, path) in PRESETS {
        let mut q = value(path);
        q.name = name.to_string();
        assert!(Scope::from_request(&q).is_ok(), "{name}");
        assert!(supported(name, 1));
        assert!(!supported(name, 999));
    }
    assert!(!supported("Password", 1));
    assert!(!supported("Hidden", 0));
    assert!(supported("Hidden", 2));
}

#[test]
fn incomplete_move_undo_keeps_the_destination_copy() {
    let dst = r"HKCU\Software\Duskie\Other";
    let mut q = value(PATH);
    q.op = "move".into();
    q.to = dst.into();
    let plan = Plan::edit(
        &q,
        Scope::from_request(&q).unwrap(),
        Tree::from([(PATH.into(), node(10))]),
    )
    .unwrap();
    let mut current = plan.after.clone();
    current.insert(PATH.into(), node(99));
    let safe = plan.restore(current.clone(), false).unwrap();
    assert_eq!(safe.after, current);
    assert_eq!(plan.restore(current, true).unwrap().after, plan.before);
}
