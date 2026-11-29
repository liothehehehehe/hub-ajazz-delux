use std::{
    ffi::OsString,
    fs, io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
        },
        UI::Shell::{
            FOLDERID_Desktop, IShellLinkW, KNOWN_FOLDER_FLAG, SHGetKnownFolderPath, SLGP_RAWPATH,
            ShellLink,
        },
    },
    core::{Interface, PCWSTR, w},
};

const NAME: &str = "Hub AJAZZ + Delux.lnk";

struct Apartment;

impl Apartment {
    fn open() -> io::Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn shortcut_path() -> io::Result<PathBuf> {
    let folder = unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, KNOWN_FOLDER_FLAG(0), None)? };
    // The path returned by the shell is UTF-16 and is owned by the caller.
    let path = unsafe {
        let path = PathBuf::from(OsString::from_wide(folder.as_wide()));
        CoTaskMemFree(Some(folder.0.cast()));
        path
    };
    Ok(path.join(NAME))
}

fn new_link() -> io::Result<IShellLinkW> {
    Ok(unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? })
}

fn is_ours(path: &Path, executable: &Path) -> io::Result<bool> {
    if !path.try_exists()? {
        return Ok(false);
    }
    let link = new_link()?;
    let file: IPersistFile = link.cast()?;
    let name = wide(path);
    let mut target = vec![0u16; 32768];
    unsafe {
        file.Load(PCWSTR(name.as_ptr()), STGM_READ)?;
        link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
    }
    let end = target
        .iter()
        .position(|&ch| ch == 0)
        .unwrap_or(target.len());
    let target = PathBuf::from(OsString::from_wide(&target[..end]));
    let resolved = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    if resolved(executable) == resolved(&target) {
        Ok(true)
    } else {
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "O atalho da área de trabalho aponta para outra instalação.",
        ))
    }
}

pub fn enabled() -> io::Result<bool> {
    let _apartment = Apartment::open()?;
    is_ours(&shortcut_path()?, &std::env::current_exe()?)
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let _apartment = Apartment::open()?;
    let path = shortcut_path()?;
    let executable = std::env::current_exe()?;
    if is_ours(&path, &executable)? == enabled {
        return Ok(());
    }
    if !enabled {
        return fs::remove_file(path);
    }
    let target = wide(&executable);
    let working = wide(executable.parent().unwrap_or(Path::new(".")));
    let name = wide(&path);
    let link = new_link()?;
    let file: IPersistFile = link.cast()?;
    unsafe {
        link.SetPath(PCWSTR(target.as_ptr()))?;
        link.SetWorkingDirectory(PCWSTR(working.as_ptr()))?;
        link.SetDescription(w!("Hub AJAZZ + Delux"))?;
        file.Save(PCWSTR(name.as_ptr()), true)?;
    }
    Ok(())
}
