//! Windows handle-based protection for the Server's private ledger files.
use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Component, Path, Prefix},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, LocalFree, GENERIC_ALL, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
    },
    Security::{
        AddAccessAllowedAce, AddAccessAllowedAceEx,
        Authorization::{GetSecurityInfo, SetSecurityInfo, SE_FILE_OBJECT},
        CreateWellKnownSid, EqualSid, GetAce, GetLengthSid, GetSecurityDescriptorControl,
        GetTokenInformation, InitializeAcl, InitializeSecurityDescriptor,
        SetSecurityDescriptorControl, SetSecurityDescriptorDacl, SetSecurityDescriptorOwner,
        TokenUser, WinBuiltinAdministratorsSid, WinLocalSystemSid, ACCESS_ALLOWED_ACE, ACE_HEADER,
        ACL, ACL_REVISION, CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, OBJECT_INHERIT_ACE,
        OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES,
        SECURITY_DESCRIPTOR, SE_DACL_PROTECTED, TOKEN_QUERY, TOKEN_USER,
    },
    Storage::FileSystem::{
        CreateDirectoryW, CreateFileW, CREATE_NEW, DELETE, FILE_ALL_ACCESS,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_DELETE_CHILD, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
        READ_CONTROL, WRITE_DAC, WRITE_OWNER,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

struct User {
    token: Vec<usize>,
    system: Vec<usize>,
    admins: Vec<usize>,
}

impl User {
    fn sid(&self) -> PSID {
        // SAFETY: GetTokenInformation populated this aligned buffer with TOKEN_USER.
        unsafe { (*(self.token.as_ptr() as *const TOKEN_USER)).User.Sid }
    }

    fn well_known(kind: i32) -> io::Result<Vec<usize>> {
        let mut storage = vec![0usize; 16];
        let mut size = (storage.len() * std::mem::size_of::<usize>()) as u32;
        // SAFETY: storage is aligned and its length is passed to the API.
        if unsafe { CreateWellKnownSid(kind, null_mut(), storage.as_mut_ptr().cast(), &mut size) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(storage)
    }

    fn current() -> io::Result<Self> {
        let mut token = null_mut();
        // SAFETY: output points to a valid handle slot.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut size = 0;
        // SAFETY: the first query obtains the required buffer length.
        unsafe { GetTokenInformation(token, TokenUser, null_mut(), 0, &mut size) };
        if size == 0 {
            let error = io::Error::last_os_error();
            unsafe { CloseHandle(token) };
            return Err(error);
        }
        let mut buffer = vec![0usize; (size as usize).div_ceil(std::mem::size_of::<usize>())];
        // SAFETY: buffer is aligned and at least size bytes long.
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                buffer.as_mut_ptr().cast(),
                size,
                &mut size,
            )
        };
        let error = if ok == 0 {
            Some(io::Error::last_os_error())
        } else {
            None
        };
        unsafe { CloseHandle(token) };
        if let Some(error) = error {
            return Err(error);
        }
        Ok(Self {
            token: buffer,
            system: Self::well_known(WinLocalSystemSid)?,
            admins: Self::well_known(WinBuiltinAdministratorsSid)?,
        })
    }

    fn trusted(&self, sid: PSID) -> bool {
        if sid.is_null() {
            return false;
        }
        // SAFETY: SID pointers refer to validated OS security descriptors or our token buffers.
        unsafe {
            EqualSid(sid, self.sid()) != 0
                || EqualSid(sid, self.system.as_ptr() as PSID) != 0
                || EqualSid(sid, self.admins.as_ptr() as PSID) != 0
        }
    }
}

struct Descriptor(*mut core::ffi::c_void);
impl Drop for Descriptor {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { LocalFree(self.0) };
        }
    }
}

fn validate(file: &File, user: &User, directory: bool) -> io::Result<()> {
    let metadata = file.metadata()?;
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || metadata.is_dir() != directory
        || (!directory && !metadata.is_file())
    {
        return Err(invalid("unsafe private object type"));
    }
    let mut owner: PSID = null_mut();
    let mut acl: *mut ACL = null_mut();
    let mut descriptor = Descriptor(null_mut());
    // SAFETY: the handle is live and the output pointers are valid.
    let result = unsafe {
        GetSecurityInfo(
            file.as_raw_handle() as _,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor.0,
        )
    };
    if result != 0 {
        return Err(io::Error::from_raw_os_error(result as i32));
    }
    if owner.is_null() || unsafe { EqualSid(owner, user.sid()) } == 0 || acl.is_null() {
        return Err(invalid("unsafe private owner or DACL"));
    }
    let mut control = 0u16;
    let mut revision = 0u32;
    // SAFETY: descriptor was returned by GetSecurityInfo.
    if unsafe { GetSecurityDescriptorControl(descriptor.0, &mut control, &mut revision) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if control & SE_DACL_PROTECTED == 0 {
        return Err(invalid("private DACL is not protected"));
    }
    // SAFETY: ACL and ACE entries remain owned by descriptor while inspected.
    for index in 0..unsafe { (*acl).AceCount } as u32 {
        let mut entry = null_mut();
        if unsafe { GetAce(acl, index, &mut entry) } == 0 || entry.is_null() {
            return Err(io::Error::last_os_error());
        }
        let kind = unsafe { (*(entry as *const ACE_HEADER)).AceType };
        if kind == 1 {
            continue;
        } // ACCESS_DENIED_ACE_TYPE
        if kind != 0 {
            return Err(invalid("unsupported private ACL entry"));
        }
        let sid =
            unsafe { &(*(entry as *const ACCESS_ALLOWED_ACE)).SidStart as *const u32 as PSID };
        if !user.trusted(sid) {
            return Err(invalid("private ACL grants another principal access"));
        }
    }
    Ok(())
}

// Validate the host of the stable gate: other users must not replace children.
fn validate_host(file: &File, user: &User) -> io::Result<()> {
    let mut owner: PSID = null_mut();
    let mut acl: *mut ACL = null_mut();
    let mut descriptor = Descriptor(null_mut());
    let result = unsafe {
        GetSecurityInfo(
            file.as_raw_handle() as _,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor.0,
        )
    };
    if result != 0 {
        return Err(io::Error::from_raw_os_error(result as i32));
    }
    if !user.trusted(owner) || acl.is_null() {
        return Err(invalid("untrusted lifecycle host"));
    }
    for index in 0..unsafe { (*acl).AceCount } as u32 {
        let mut entry = null_mut();
        if unsafe { GetAce(acl, index, &mut entry) } == 0 || entry.is_null() {
            return Err(io::Error::last_os_error());
        }
        let kind = unsafe { (*(entry as *const ACE_HEADER)).AceType };
        if kind == 1 {
            continue;
        }
        if kind != 0 {
            return Err(invalid("unsupported lifecycle host ACL"));
        }
        let ace = unsafe { &*(entry as *const ACCESS_ALLOWED_ACE) };
        let sid = &ace.SidStart as *const u32 as PSID;
        if !user.trusted(sid)
            && ace.Mask & (FILE_DELETE_CHILD | DELETE | WRITE_DAC | WRITE_OWNER | GENERIC_ALL) != 0
        {
            return Err(invalid("lifecycle host allows replacement"));
        }
    }
    Ok(())
}

fn protect_new(file: &File, user: &User, directory: bool) -> io::Result<()> {
    // SAFETY: sid belongs to the current token buffer and is valid.
    let sid_length = unsafe { GetLengthSid(user.sid()) } as usize;
    let size = std::mem::size_of::<ACL>() + std::mem::size_of::<ACCESS_ALLOWED_ACE>() + sid_length;
    let mut storage = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
    let acl = storage.as_mut_ptr() as *mut ACL;
    // SAFETY: ACL storage is aligned, writable and large enough for the ACE and SID.
    if unsafe {
        InitializeAcl(
            acl,
            (storage.len() * std::mem::size_of::<usize>()) as u32,
            ACL_REVISION,
        )
    } == 0
        || unsafe { AddAccessAllowedAce(acl, ACL_REVISION, FILE_ALL_ACCESS, user.sid()) } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: file handle and ACL/SID buffers remain alive for the call.
    let result = unsafe {
        SetSecurityInfo(
            file.as_raw_handle() as _,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION
                | DACL_SECURITY_INFORMATION
                | PROTECTED_DACL_SECURITY_INFORMATION,
            user.sid(),
            null_mut(),
            acl,
            null(),
        )
    };
    if result != 0 {
        return Err(io::Error::from_raw_os_error(result as i32));
    }
    validate(file, user, directory)
}

#[cfg(test)]
pub(crate) fn protect_test_directory(path: &Path) -> io::Result<()> {
    let user = User::current()?;
    let directory = OpenOptions::new()
        .read(true)
        .access_mode(FILE_READ_ATTRIBUTES | READ_CONTROL | WRITE_DAC | WRITE_OWNER)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let metadata = directory.metadata()?;
    if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(invalid("unsafe test directory"));
    }
    protect_new(&directory, &user, true)
}

pub(crate) struct ParentGuard {
    _directories: Vec<File>,
    user: User,
}

impl ParentGuard {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        Self::open_with_host(path, false)
    }

    fn open_with_host(path: &Path, host: bool) -> io::Result<Self> {
        let parent = path
            .parent()
            .ok_or_else(|| invalid("private file has no parent"))?;
        if !parent.is_absolute() {
            return Err(invalid("private path must be absolute"));
        }
        let user = User::current()?;
        let mut current = std::path::PathBuf::new();
        let mut directories = Vec::new();
        for component in parent.components() {
            match component {
                Component::Prefix(prefix) => {
                    if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) {
                        return Err(invalid("private path must be on a local drive"));
                    }
                    current.push(prefix.as_os_str());
                }
                Component::RootDir => current.push(component.as_os_str()),
                Component::Normal(name) => current.push(name),
                _ => return Err(invalid("invalid private path component")),
            }
            if matches!(component, Component::Prefix(_)) {
                continue;
            }
            let directory = OpenOptions::new()
                .read(true)
                .access_mode(FILE_READ_ATTRIBUTES | READ_CONTROL)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&current)?;
            let metadata = directory.metadata()?;
            if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            {
                return Err(invalid("untrusted private path directory"));
            }
            directories.push(directory);
        }
        let last = directories
            .last()
            .ok_or_else(|| invalid("private parent missing"))?;
        if host {
            validate_host(last, &user)?;
        } else {
            validate(last, &user, true)?;
        }
        Ok(Self {
            _directories: directories,
            user,
        })
    }

    pub(crate) fn open_existing(&self, path: &Path, write: bool) -> io::Result<File> {
        let file = OpenOptions::new()
            .read(true)
            .write(write)
            .access_mode(GENERIC_READ | if write { GENERIC_WRITE } else { 0 } | READ_CONTROL)
            .share_mode(FILE_SHARE_READ | if write { FILE_SHARE_WRITE } else { 0 })
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        validate(&file, &self.user, false)?;
        Ok(file)
    }

    pub(crate) fn create_new(&self, path: &Path, read: bool) -> io::Result<File> {
        let file = OpenOptions::new()
            .read(read)
            .write(true)
            .create_new(true)
            .access_mode(
                GENERIC_WRITE
                    | if read { GENERIC_READ } else { 0 }
                    | READ_CONTROL
                    | WRITE_DAC
                    | WRITE_OWNER,
            )
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        protect_new(&file, &self.user, false)?;
        Ok(file)
    }
}

/// A protected directory and shared lock retained for one lifecycle gate.
pub(crate) struct LifecycleGate {
    _parent: ParentGuard,
    _lock: File,
}

pub(crate) fn lifecycle_gate(root: &Path) -> io::Result<LifecycleGate> {
    use fs2::FileExt;
    let host = root
        .parent()
        .ok_or_else(|| invalid("lifecycle root has no parent"))?;
    let directory = host.join(".cg-lifecycle");
    let _host = ParentGuard::open_with_host(&directory, true)?;
    let user = User::current()?;
    let sid_length = unsafe { GetLengthSid(user.sid()) } as usize;
    let size = std::mem::size_of::<ACL>() + std::mem::size_of::<ACCESS_ALLOWED_ACE>() + sid_length;
    let mut storage = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
    let acl = storage.as_mut_ptr() as *mut ACL;
    let mut descriptor: SECURITY_DESCRIPTOR = unsafe { std::mem::zeroed() };
    let descriptor_ptr = &mut descriptor as *mut SECURITY_DESCRIPTOR as *mut core::ffi::c_void;
    if unsafe {
        InitializeAcl(
            acl,
            (storage.len() * std::mem::size_of::<usize>()) as u32,
            ACL_REVISION,
        )
    } == 0
        || unsafe {
            AddAccessAllowedAceEx(
                acl,
                ACL_REVISION,
                OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE,
                FILE_ALL_ACCESS,
                user.sid(),
            )
        } == 0
        || unsafe { InitializeSecurityDescriptor(descriptor_ptr, 1) } == 0
        || unsafe { SetSecurityDescriptorDacl(descriptor_ptr, 1, acl, 0) } == 0
        || unsafe { SetSecurityDescriptorOwner(descriptor_ptr, user.sid(), 0) } == 0
        || unsafe {
            SetSecurityDescriptorControl(descriptor_ptr, SE_DACL_PROTECTED, SE_DACL_PROTECTED)
        } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let attrs = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor_ptr,
        bInheritHandle: 0,
    };
    let wide: Vec<u16> = directory
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    if unsafe { CreateDirectoryW(wide.as_ptr(), &attrs) } == 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error);
        }
    }
    let path = directory.join("gate.lock");
    let parent = ParentGuard::open(&path)?;
    let wide_file: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe {
        CreateFileW(
            wide_file.as_ptr(),
            GENERIC_READ | GENERIC_WRITE | READ_CONTROL | WRITE_DAC | WRITE_OWNER,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            &attrs,
            CREATE_NEW,
            FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    let file = if handle == INVALID_HANDLE_VALUE {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error);
        }
        parent.open_existing(&path, true)?
    } else {
        let file = unsafe { File::from_raw_handle(handle as _) };
        protect_new(&file, &user, false)?;
        file
    };
    FileExt::try_lock_shared(&file)?;
    Ok(LifecycleGate {
        _parent: parent,
        _lock: file,
    })
}
