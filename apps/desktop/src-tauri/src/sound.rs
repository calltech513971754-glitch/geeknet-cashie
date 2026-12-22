//! The soft Fable reminder chime, played by Windows itself. It used to be played inside the timer
//! pop-up's web view, which stays silent in a window nobody has clicked yet and while it is hidden.

/// Two soft notes, about one second (the sound the owner chose).
#[cfg(windows)]
static CHIME: &[u8] = include_bytes!("../assets/fable-chime.wav");

/// Plays the chime once without waiting for it to end. Does nothing on other systems.
pub fn play_chime() {
    #[cfg(windows)]
    {
        #[link(name = "winmm")]
        extern "system" {
            fn PlaySoundW(sound: *const u16, module: *mut core::ffi::c_void, flags: u32) -> i32;
        }
        const SND_ASYNC: u32 = 0x0001;
        const SND_NODEFAULT: u32 = 0x0002;
        const SND_MEMORY: u32 = 0x0004;
        // SAFETY: with SND_MEMORY the first argument is a pointer to a whole WAV file in memory;
        // CHIME is static, so it outlives the asynchronous playback.
        unsafe {
            PlaySoundW(CHIME.as_ptr().cast(), std::ptr::null_mut(), SND_ASYNC | SND_NODEFAULT | SND_MEMORY);
        }
    }
}
