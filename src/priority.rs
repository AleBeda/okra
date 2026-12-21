//! Thread priorities (owner: the terminal UI must stay responsive while every core works).
//! The workers run below the UI: Windows and Linux lower their priority; macOS raises the
//! UI thread's QoS instead (a lowered QoS would move the workers to the efficiency cores).
//! And the quick exit of a quit.

/// Lowers the calling worker thread's priority below the UI's (Windows, Linux).
pub fn worker() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThread() -> isize;
            fn SetThreadPriority(thread: isize, priority: i32) -> i32;
        }
        const THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;
        // SAFETY: the pseudo-handle of the calling thread; no memory is passed.
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
    }
    #[cfg(target_os = "linux")]
    // SAFETY: plain system calls on the calling thread's id (Linux nice is per thread).
    unsafe {
        let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
        libc::setpriority(libc::PRIO_PROCESS, tid, 5);
    }
}

/// Raises the calling (UI) thread's priority above the workers' (macOS).
pub fn interactive() {
    #[cfg(target_os = "macos")]
    // SAFETY: sets the calling thread's QoS class; no memory is passed.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0);
    }
}

/// Ends the process at once, the workers still running: without the libraries' teardown
/// (`exit` destroys ONNX Runtime's globals under the workers' feet, failing their pages).
pub fn exit(code: i32) -> ! {
    #[cfg(unix)]
    // SAFETY: ends the process; nothing after it runs.
    unsafe {
        libc::_exit(code)
    }
    // Windows' ExitProcess stops the other threads before the libraries are unloaded.
    #[cfg(not(unix))]
    std::process::exit(code)
}
