use std::sync::OnceLock;

#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundA(sound: *const u8, module: *mut std::ffi::c_void, flags: u32) -> i32;
}

fn wav() -> Vec<u8> {
    const RATE: u32 = 44_100;
    const COUNT: u32 = RATE * 8 / 10;
    const SIZE: u32 = COUNT * 2;
    let mut wave = Vec::with_capacity((44 + SIZE) as usize);
    wave.extend_from_slice(b"RIFF");
    wave.extend_from_slice(&(36 + SIZE).to_le_bytes());
    wave.extend_from_slice(b"WAVEfmt ");
    wave.extend_from_slice(&16u32.to_le_bytes());
    wave.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wave.extend_from_slice(&1u16.to_le_bytes()); // Mono
    wave.extend_from_slice(&RATE.to_le_bytes());
    wave.extend_from_slice(&(RATE * 2).to_le_bytes());
    wave.extend_from_slice(&2u16.to_le_bytes());
    wave.extend_from_slice(&16u16.to_le_bytes());
    wave.extend_from_slice(b"data");
    wave.extend_from_slice(&SIZE.to_le_bytes());

    for i in 0..COUNT {
        let time = f64::from(i) / f64::from(RATE);
        let mut sample = 0.0;
        for (index, frequency) in [523.25, 659.25, 783.99].into_iter().enumerate() {
            let local = time - index as f64 * 0.13;
            if (0.0..0.54).contains(&local) {
                let attack = (local / 0.035).min(1.0);
                let decay = (1.0 - local / 0.54).powi(2);
                sample += (std::f64::consts::TAU * frequency * local).sin() * attack * decay * 0.22;
            }
        }
        wave.extend_from_slice(
            &((sample.clamp(-1.0, 1.0) * f64::from(i16::MAX)) as i16).to_le_bytes(),
        );
    }
    wave
}

pub fn play() -> Result<(), String> {
    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;
    static WAVE: OnceLock<Vec<u8>> = OnceLock::new();

    // PlaySound reads asynchronously, so the WAV must remain valid after this call.
    let wave = WAVE.get_or_init(wav);
    let result = unsafe {
        PlaySoundA(
            wave.as_ptr(),
            std::ptr::null_mut(),
            SND_ASYNC | SND_NODEFAULT | SND_MEMORY,
        )
    };
    if result == 0 {
        return Err("Windows could not play the reminder sound.".into());
    }
    Ok(())
}
