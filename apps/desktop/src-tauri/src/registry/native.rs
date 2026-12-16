//! Windows handles never cross threads or leave this module.
use super::*;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Security::Cryptography::*,
    Security::*,
    Storage::FileSystem::{CommitTransaction, CreateTransaction, RollbackTransaction},
    System::Registry::*,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn os(code: u32) -> R<()> {
    match code {
        0 => Ok(()),
        5 => Err("Access denied".into()),
        _ => Err(format!(
            "Windows Registry error {code}. No unverified changes will be applied."
        )),
    }
}
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
struct Tx(HANDLE, std::cell::RefCell<BTreeSet<String>>);
impl Drop for Tx {
    fn drop(&mut self) {
        unsafe {
            RollbackTransaction(self.0);
            CloseHandle(self.0);
        }
    }
}
#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryKey(key: HKEY, class: u32, out: *mut u32, len: u32, used: *mut u32) -> i32;
}
fn flags(key: HKEY) -> R<u32> {
    let mut f = [0; 3];
    let mut len = 0;
    // KeyFlagsInformation. Refuse unsupported Windows builds, links and temporary keys.
    if unsafe { NtQueryKey(key, 5, f.as_mut_ptr(), 12, &mut len) } < 0 || len != 12 {
        return Err("Could not verify Registry key flags.".into());
    }
    Ok(f[1] & 3)
}
fn hive(path: &str) -> HKEY {
    if path.starts_with("HKCU\\") {
        HKEY_CURRENT_USER
    } else {
        HKEY_LOCAL_MACHINE
    }
}
impl Tx {
    fn new() -> R<Self> {
        let h = unsafe { CreateTransaction(null_mut(), null_mut(), 0, 0, 0, 60000, null()) };
        if h == INVALID_HANDLE_VALUE || h.is_null() {
            return Err("Registry transactions unavailable.".into());
        }
        Ok(Self(h, Default::default()))
    }
    fn open(&self, p: &str, access: u32) -> R<Option<Key>> {
        let mut h = null_mut();
        let code = unsafe {
            RegOpenKeyTransactedW(
                hive(p),
                wide(&p[5..]).as_ptr(),
                REG_OPTION_OPEN_LINK,
                access | KEY_WOW64_64KEY,
                &mut h,
                self.0,
                null(),
            )
        };
        if code == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        os(code)?;
        let k = Key(h);
        // Windows marks newly created transaction keys volatile until commit.
        // Only accept that flag for keys this transaction just created.
        let bits = flags(h)?;
        if bits != 0 && !(bits == 1 && self.1.borrow().contains(p)) {
            return Err("Linked or volatile keys cannot be backed up safely.".into());
        }
        Ok(Some(k))
    }
    fn ancestors(&self, p: &str) -> R<()> {
        for (i, _) in p.match_indices('\\').skip(1) {
            let a = &p[..i];
            // Windows owns this well-known system alias.
            if a.eq_ignore_ascii_case(r"HKLM\System\CurrentControlSet") {
                continue;
            }
            self.open(a, KEY_QUERY_VALUE)?
                .ok_or("Parent missing. Create the parent key first.")?;
        }
        Ok(())
    }
    fn snapshot(&self, scope: &Scope, write: bool) -> R<Tree> {
        let mut tree = Tree::new();
        let mut stack = scope.roots.clone();
        let mut budget = 1024 * 1024usize;
        for p in &stack {
            self.ancestors(p)?;
        }
        while let Some(p) = stack.pop() {
            if tree.len() >= 128 || policy::path(&p)? != p {
                return Err("Branch is too large or contains unsupported keys.".into());
            }
            policy::check(&p, scope.name.as_deref(), write)?;
            let Some(k) = self.open(&p, KEY_READ)? else {
                if scope.roots.contains(&p) {
                    continue;
                }
                return Err("Branch changed during inspection.".into());
            };
            let acl = k.permissions()?;
            let mut values = BTreeMap::new();
            if let Some(n) = &scope.name {
                if let Some(v) = k.value(n, &mut budget)? {
                    values.insert(n.clone(), v);
                }
            } else {
                k.check_class()?;
                for index in 0.. {
                    let Some(name) = k.child(index, false)? else {
                        break;
                    };
                    policy::check(&p, Some(&name), write)?;
                    let data = k
                        .value(&name, &mut budget)?
                        .ok_or("Incomplete value snapshot.")?;
                    values.insert(name, data);
                }
                for index in 0.. {
                    let Some(name) = k.child(index, true)? else {
                        break;
                    };
                    if stack.len() >= 128 {
                        return Err("Too many keys.".into());
                    }
                    stack.push(format!("{p}\\{name}"));
                }
            }
            tree.insert(p, Node { values, acl });
        }
        Ok(tree)
    }
    fn create(&self, p: &str) -> R<Key> {
        let mut h = null_mut();
        let mut disposition = 0;
        let (parent, leaf) = p.rsplit_once('\\').ok_or("Parent missing.")?;
        let parent = self
            .open(parent, KEY_CREATE_SUB_KEY | KEY_QUERY_VALUE)?
            .ok_or("Parent missing.")?;
        os(unsafe {
            RegCreateKeyTransactedW(
                parent.0,
                wide(leaf).as_ptr(),
                0,
                null(),
                0,
                KEY_READ | KEY_SET_VALUE | KEY_WOW64_64KEY,
                null(),
                &mut h,
                &mut disposition,
                self.0,
                null(),
            )
        })?;
        let key = Key(h);
        if disposition != REG_CREATED_NEW_KEY {
            return Err("Destination changed.".into());
        }
        self.1.borrow_mut().insert(p.to_owned());
        Ok(key)
    }
    fn apply(&self, plan: &Plan) -> R<()> {
        plan.validate()?;
        if self.snapshot(&plan.scope, true)? != plan.before {
            return Err("Registry changed. Review again.".into());
        }
        // Recreating keys uses Windows inheritance. Never remove a key with
        // custom permissions that cannot be reproduced by its parent.
        for (p, node) in &plan.before {
            if plan.after.contains_key(p) {
                continue;
            }
            let (parent, _) = p.rsplit_once('\\').ok_or("Missing parent key.")?;
            let parent = self.open(parent, KEY_READ)?.ok_or("Parent missing.")?;
            if parent.permissions()? != node.acl {
                return Err(
                    "Custom permissions prevent a complete branch restore. Nothing changed.".into(),
                );
            }
        }
        for (p, node) in &plan.after {
            let old = plan.before.get(p);
            if old == Some(node) {
                continue;
            }
            let k = if let Some(old) = old {
                let k = self
                    .open(p, KEY_SET_VALUE | KEY_QUERY_VALUE)?
                    .ok_or("Key disappeared.")?;
                for n in old.values.keys().filter(|n| !node.values.contains_key(*n)) {
                    os(unsafe { RegDeleteValueW(k.0, wide(n).as_ptr()) })?;
                }
                k
            } else {
                self.create(p)?
            };
            for (name, v) in &node.values {
                if old.and_then(|o| o.values.get(name)) != Some(v) {
                    os(unsafe {
                        RegSetValueExW(
                            k.0,
                            wide(name).as_ptr(),
                            0,
                            v.kind,
                            v.bytes.as_ptr(),
                            v.bytes.len() as u32,
                        )
                    })?;
                }
            }
        }
        for p in plan
            .before
            .keys()
            .rev()
            .filter(|p| !plan.after.contains_key(*p))
        {
            os(unsafe {
                RegDeleteKeyTransactedW(
                    hive(p),
                    wide(&p[5..]).as_ptr(),
                    KEY_WOW64_64KEY,
                    0,
                    self.0,
                    null(),
                )
            })?;
        }
        let result = self.snapshot(&plan.scope, true)?;
        if !matches_result(plan, &result) {
            return Err("Permissions or data would differ. Rolled back.".into());
        }
        if unsafe { CommitTransaction(self.0) } == 0 {
            return Err("Windows rejected the transaction.".into());
        }
        Ok(())
    }
}
impl Key {
    fn check_class(&self) -> R<()> {
        let mut class = [0u16; 256];
        let mut len = 256;
        os(unsafe {
            RegQueryInfoKeyW(
                self.0,
                class.as_mut_ptr(),
                &mut len,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        })?;
        if len != 0 {
            return Err("Custom key classes cannot be restored safely.".into());
        }
        Ok(())
    }
    fn permissions(&self) -> R<Vec<u8>> {
        let mask =
            OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
        let mut n = 0;
        let e = unsafe { RegGetKeySecurity(self.0, mask, null_mut(), &mut n) };
        if e != ERROR_INSUFFICIENT_BUFFER || n == 0 || n > 65536 {
            return Err("Cannot verify key permissions.".into());
        }
        let mut buf = vec![0; n as usize];
        os(unsafe { RegGetKeySecurity(self.0, mask, buf.as_mut_ptr().cast(), &mut n) })?;
        Ok(buf)
    }
    fn child(&self, i: u32, sub: bool) -> R<Option<String>> {
        let mut name = [0u16; 256];
        let mut len = 256;
        let code = unsafe {
            if sub {
                RegEnumKeyExW(
                    self.0,
                    i,
                    name.as_mut_ptr(),
                    &mut len,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            } else {
                RegEnumValueW(
                    self.0,
                    i,
                    name.as_mut_ptr(),
                    &mut len,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            }
        };
        if code == ERROR_NO_MORE_ITEMS {
            return Ok(None);
        }
        os(code)?;
        Ok(Some(
            String::from_utf16(&name[..len as usize]).map_err(|_| "Unsupported key name.")?,
        ))
    }
    fn value(&self, n: &str, budget: &mut usize) -> R<Option<Data>> {
        let name = wide(n);
        let mut kind = 0;
        let mut len = 0;
        let code = unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ptr(),
                null(),
                &mut kind,
                null_mut(),
                &mut len,
            )
        };
        if code == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        os(code)?;
        if !matches!(kind, 1 | 2 | 3 | 4 | 7 | 11) || len > 65536 {
            return Err("Unsupported or oversized value. Cannot make a complete backup.".into());
        }
        *budget = budget
            .checked_sub(256 + len as usize)
            .ok_or("Backup exceeds the local limit.")?;
        let mut bytes = vec![0; len as usize];
        os(unsafe {
            RegQueryValueExW(
                self.0,
                name.as_ptr(),
                null(),
                &mut kind,
                bytes.as_mut_ptr(),
                &mut len,
            )
        })?;
        if len as usize != bytes.len() {
            return Err("Data changed during inspection.".into());
        }
        let data = Data { kind, bytes };
        if matches!(kind, 1 | 2 | 7) {
            let text = data.show().to_ascii_lowercase();
            if [
                "password=",
                "bearer ",
                "token=",
                "private key",
                "apikey=",
                "client_secret",
                "authorization:",
            ]
            .iter()
            .any(|v| text.contains(v))
            {
                return Err("Sensitive data blocked.".into());
            }
        }
        Ok(Some(data))
    }
}
pub fn read(scope: &Scope, write: bool) -> R<Tree> {
    Tx::new()?.snapshot(scope, write)
}
pub fn apply(plan: &Plan) -> R<()> {
    Tx::new()?.apply(plan)
}
pub fn crypt(input: &[u8], seal: bool) -> R<Vec<u8>> {
    let blob = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &blob,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &blob,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err("Windows could not protect or verify the local backup.".into());
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(bytes)
    }
}

pub fn elevate(id: &str, digest: &str) -> R<()> {
    use windows_sys::Win32::{System::Threading::*, UI::Shell::*};
    let exe = std::env::current_exe().map_err(|_| "Cannot locate Duskie.")?;
    let exe = wide(exe.to_str().ok_or("Unsupported installation path.")?);
    let verb = wide("runas");
    let args = wide(&format!("--registry-approved {id} {digest}"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: exe.as_ptr(),
        lpParameters: args.as_ptr(),
        nShow: 1,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err("Windows administrator approval canceled or unavailable.".into());
        }
        let mut code = 1;
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        if code != 0 {
            return Err(
                "Administrator review canceled, expired or blocked. No verified change.".into(),
            );
        }
    }
    Ok(())
}
pub fn review_elevated() -> R<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 4 {
        return Err("Missing review.".into());
    }
    let id = &args[2];
    let created = (valid(id)?.timestamp_ms() / 1000) as i64;
    let dir = folder()?;
    let (plan, digest) = load(&dir, id)?;
    plan.validate()?;
    if digest != args[3]
        || !plan.scope.roots.iter().all(|s| s.starts_with("HKLM\\"))
        || dir.join(format!("{id}.ok")).exists()
        || !(0..120).contains(&(now() - created))
    {
        return Err("Invalid approval.".into());
    }
    let text = format!(
        "Apply this exact system-wide Registry change?\n{}\n{}\n\nBefore\n{}\n\nAfter\n{}\n\n{}",
        plan.scope.roots.join(" → "),
        plan.scope.name.as_deref().unwrap_or("Whole branch"),
        describe(&plan.scope, &plan.before),
        describe(&plan.scope, &plan.after),
        policy::effect(
            &plan.scope.roots[0],
            plan.scope.name.as_deref().unwrap_or("")
        )
    );
    if text.len() > 3500 {
        return Err("Change too large for administrator review.".into());
    }
    let answer = unsafe {
        MessageBoxW(
            null_mut(),
            wide(&text).as_ptr(),
            wide("Duskie · Administrator review").as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND,
        )
    };
    if answer != IDYES || !(0..120).contains(&(now() - created)) || load(&dir, id)?.1 != digest {
        return Err("Review canceled.".into());
    }
    apply(&plan)
}
