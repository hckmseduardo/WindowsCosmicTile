use windows_sys::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};

/// Owned by the UI thread, which must also release its execution request.
#[derive(Default)]
pub struct KeepAwake {
    enabled: bool,
    preferred: bool,
}
impl KeepAwake {
    pub fn from_preference(preferred: bool) -> Self {
        let mut awake = Self {
            preferred,
            enabled: false,
        };
        if let Err(error) = awake.set_request(preferred) {
            eprintln!("Could not restore keep awake: {error}");
        }
        awake
    }
    pub fn preferred(&self) -> bool {
        self.preferred
    }
    pub fn enabled(&self) -> bool {
        self.enabled
    }
    pub fn toggle(&mut self) -> Result<(), std::io::Error> {
        let next = !self.enabled;
        self.set_request(next)?;
        self.preferred = next;
        Ok(())
    }
    fn set_request(&mut self, next: bool) -> Result<(), std::io::Error> {
        if next == self.enabled {
            return Ok(());
        }
        let flags = ES_CONTINUOUS
            | if next {
                ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
            } else {
                0
            };
        if unsafe { SetThreadExecutionState(flags) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        self.enabled = next;
        Ok(())
    }
    pub fn release(&mut self) {
        let _ = self.set_request(false);
    }
}
impl Drop for KeepAwake {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_and_relaunch_preserve_the_last_choice() {
        let mut awake = KeepAwake::from_preference(false);
        assert!(!awake.enabled());
        awake.toggle().unwrap();
        assert!(awake.enabled());
        awake.release();
        assert!(!awake.enabled());
        assert!(awake.preferred());
        let mut awake = KeepAwake::from_preference(awake.preferred());
        assert!(awake.enabled());
        awake.toggle().unwrap();
        assert!(!awake.enabled());
        assert!(!awake.preferred());
        assert!(!KeepAwake::from_preference(awake.preferred()).enabled());
    }
}
