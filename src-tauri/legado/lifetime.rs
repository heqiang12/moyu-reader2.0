#[cfg(windows)]
pub fn ensure_child_lifetime() -> Result<(), String> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, SetInformationJobObject, JobObjectExtendedLimitInformation, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    // Statics are not dropped: the kernel closes this handle only when this process exits.
    // Children inherit the job at creation, avoiding the spawn→assign orphan race.
    static JOB: OnceLock<Result<OwnedHandle, String>> = OnceLock::new();
    JOB.get_or_init(|| unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() { return Err(format!("创建核心进程Job失败: {}", std::io::Error::last_os_error())); }
        let handle = OwnedHandle::from_raw_handle(raw);
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(raw, JobObjectExtendedLimitInformation, &limits as *const _ as _, std::mem::size_of_val(&limits) as u32) == 0 {
            return Err(format!("设置核心进程Job失败: {}", std::io::Error::last_os_error()));
        }
        if AssignProcessToJobObject(raw, GetCurrentProcess()) == 0 {
            return Err(format!("绑定核心父进程Job失败，未启动JVM: {}", std::io::Error::last_os_error()));
        }
        Ok(handle)
    }).as_ref().map(|_| ()).map_err(Clone::clone)
}

#[cfg(not(windows))]
pub fn ensure_child_lifetime() -> Result<(), String> {
    Err("核心父进程异常退出的生命周期目前只实现Windows版本".into())
}
