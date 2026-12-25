//! Os efeitos de DJ que tocam no começo de uma mistura (`sound_effects.py`).

use crate::planner::Profile;

/// O nome do arquivo de efeito de cada perfil, em `src/player/autodj/sounds`.
pub fn effect_name(profile: Profile) -> &'static str {
    match profile {
        Profile::Smooth => "fast_small_sweep_transition.wav",
        Profile::Party => "dj_record_swipe.wav",
        Profile::Electronic => "swell_vinyl_scratch.wav",
    }
}

/// Os bytes do efeito do perfil, embutidos no programa.
pub fn effect_bytes(profile: Profile) -> &'static [u8] {
    match profile {
        Profile::Smooth => include_bytes!("../../../../src/player/autodj/sounds/fast_small_sweep_transition.wav"),
        Profile::Party => include_bytes!("../../../../src/player/autodj/sounds/dj_record_swipe.wav"),
        Profile::Electronic => include_bytes!("../../../../src/player/autodj/sounds/swell_vinyl_scratch.wav"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_profile_has_its_own_effect() {
        assert_eq!(effect_name(Profile::Party), "dj_record_swipe.wav");
        assert_eq!(effect_name(Profile::Smooth), "fast_small_sweep_transition.wav");
        assert_eq!(effect_name(Profile::Electronic), "swell_vinyl_scratch.wav");
    }

    #[test]
    fn the_embedded_effects_are_wave_files() {
        for profile in Profile::ALL {
            let bytes = effect_bytes(profile);
            assert!(bytes.len() > 1000);
            assert_eq!(&bytes[..4], b"RIFF");
            assert_eq!(&bytes[8..12], b"WAVE");
        }
    }
}
