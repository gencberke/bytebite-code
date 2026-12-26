//! Create an owner-only Windows directory atomically and verify its DACL
//! on every reuse. The returned handle denies renames until the caller is done.
use std::{
    fs::{File, OpenOptions},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
    ptr::{addr_of_mut, null_mut},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, LocalFree},
    Security::{
        ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, AddAccessAllowedAceEx,
        Authorization::{GetSecurityInfo, SE_FILE_OBJECT},
        CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, EqualSid, GetAce,
        GetSecurityDescriptorControl, GetTokenInformation, InitializeAcl, OBJECT_INHERIT_ACE,
        OWNER_SECURITY_INFORMATION, PSID, SE_DACL_PRESENT, SE_DACL_PROTECTED, SECURITY_ATTRIBUTES,
        SECURITY_DESCRIPTOR, SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    Storage::FileSystem::{
        CreateDirectoryW, FILE_ALL_ACCESS, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY,
        FILE_SHARE_READ, FILE_SHARE_WRITE, READ_CONTROL,
    },
    System::{
        SystemServices::{ACCESS_ALLOWED_ACE_TYPE, SECURITY_DESCRIPTOR_REVISION},
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

const INHERIT: u32 = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;

pub fn private_directory(path: &Path) -> Result<File, String> {
    let failure = "Could not verify the private application folder.";
    // The token's default owner can be a group. Use the actual user for
    // both creation and verification, even on an elevated launch.
    let mut token = null_mut();
    let mut length = 0;
    let mut user = [0usize;
        (size_of::<TOKEN_USER>() + SECURITY_MAX_SID_SIZE as usize).div_ceil(size_of::<usize>())];
    // SAFETY: TokenUser stores its SID inside the aligned buffer, kept alive
    // in this scope until after both calls using the SID.
    let sid = unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(failure.into());
        }
        let read = GetTokenInformation(
            token,
            TokenUser,
            user.as_mut_ptr().cast(),
            size_of_val(&user) as u32,
            &mut length,
        );
        CloseHandle(token);
        if read == 0 {
            return Err(failure.into());
        }
        (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid
    };
    if !create(path, sid) {
        return Err(failure.into());
    }
    let folder = OpenOptions::new()
        // A metadata-only handle does not participate in Windows delete
        // sharing. Request directory read access so this handle pins the name.
        .access_mode(READ_CONTROL | FILE_LIST_DIRECTORY)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| failure)?;
    use std::os::windows::fs::MetadataExt;
    if !folder
        .metadata()
        .is_ok_and(|m| m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
        || !private(&folder, sid)
    {
        return Err(failure.into());
    }
    Ok(folder)
}

fn create(path: &Path, sid: PSID) -> bool {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = [0u32;
        (size_of::<ACL>() + size_of::<ACCESS_ALLOWED_ACE>() + SECURITY_MAX_SID_SIZE as usize)
            .div_ceil(size_of::<u32>())];
    let acl = buffer.as_mut_ptr().cast();
    // SAFETY: the aligned ACL, descriptor, token SID and terminated name
    // are live until CreateDirectoryW returns. Never repair an existing ACL.
    unsafe {
        if InitializeAcl(acl, size_of_val(&buffer) as u32, ACL_REVISION) == 0
            || AddAccessAllowedAceEx(acl, ACL_REVISION, INHERIT, FILE_ALL_ACCESS, sid) == 0
        {
            return false;
        }
        let mut descriptor = SECURITY_DESCRIPTOR {
            Revision: SECURITY_DESCRIPTOR_REVISION as u8,
            Control: SE_DACL_PRESENT | SE_DACL_PROTECTED,
            Owner: sid,
            Dacl: acl,
            ..Default::default()
        };
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: addr_of_mut!(descriptor).cast(),
            bInheritHandle: 0,
        };
        CreateDirectoryW(name.as_ptr(), &attributes) != 0 || GetLastError() == ERROR_ALREADY_EXISTS
    }
}

fn private(folder: &File, sid: PSID) -> bool {
    let mut descriptor = null_mut();
    let mut owner = null_mut();
    let mut acl = null_mut();
    let mut ace = null_mut();
    let mut control = 0;
    let mut revision = 0;
    // SAFETY: the owner, DACL and ACE are borrowed from the returned
    // descriptor and inspected only before it is freed.
    unsafe {
        if GetSecurityInfo(
            folder.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let allowed = !owner.is_null()
            && EqualSid(owner, sid) != 0
            && GetSecurityDescriptorControl(descriptor, &mut control, &mut revision) != 0
            && control & SE_DACL_PROTECTED != 0
            && !acl.is_null()
            && (*acl).AceCount == 1
            && GetAce(acl, 0, &mut ace) != 0
            && {
                let entry = ace.cast::<ACCESS_ALLOWED_ACE>();
                (*entry).Header.AceType as u32 == ACCESS_ALLOWED_ACE_TYPE
                    && (*entry).Mask == FILE_ALL_ACCESS
                    && (*entry).Header.AceFlags as u32 == INHERIT
                    && EqualSid(addr_of_mut!((*entry).SidStart).cast(), sid) != 0
            };
        LocalFree(descriptor);
        allowed
    }
}

#[test]
fn only_reuses_the_private_folder_and_never_a_junction() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("usage");
    let pin = private_directory(&path).unwrap();
    assert!(private_directory(&path).is_ok());
    assert!(std::fs::rename(&path, root.path().join("moved")).is_err());
    drop(pin);
    let other = root.path().join("ordinary");
    std::fs::create_dir(&other).unwrap();
    assert!(private_directory(&other).is_err());
    let link = root.path().join("link");
    assert!(
        std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link)
            .arg(&path)
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(private_directory(&link).is_err());
}
