//! tr3wave's own version, and `min_tr3wave`: the oldest tr3wave a skin or
//! plug-in says it works with. It is read before anything else in its
//! file, so a newer skin is refused for its version and not for a key this
//! tr3wave does not know.

/// This tr3wave's version: the whole workspace shares one.
pub const TR3WAVE: &str = env!("CARGO_PKG_VERSION");

/// `major.minor.patch`.
fn parse(v: &str) -> Option<(u32, u32, u32)> {
    let mut parts = v.split('.').map(|p| p.parse::<u32>().ok().filter(|_| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())));
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

/// Ok when this tr3wave is `min` or newer.
pub fn check_min(min: &str) -> Result<(), String> {
    check_min_against(min, TR3WAVE)
}

fn check_min_against(min: &str, this: &str) -> Result<(), String> {
    let need = parse(min).ok_or_else(|| format!("min_tr3wave {min:?} is not a version like \"0.8.0\""))?;
    match parse(this) {
        Some(have) if have < need => Err(format!("needs tr3wave {min} or newer; this is {this}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_or_a_newer_tr3wave_is_enough() {
        assert_eq!(check_min_against("0.8.0", "0.8.0"), Ok(()));
        assert_eq!(check_min_against("0.8.0", "0.8.1"), Ok(()));
        assert_eq!(check_min_against("0.8.0", "0.10.0"), Ok(()), "compared as numbers, not text");
        assert_eq!(check_min_against("0.8.0", "1.0.0"), Ok(()));
        assert_eq!(check_min_against("0.9.0", "0.8.5").unwrap_err(), "needs tr3wave 0.9.0 or newer; this is 0.8.5");
        assert_eq!(check_min_against("0.8.1", "0.8.0").unwrap_err(), "needs tr3wave 0.8.1 or newer; this is 0.8.0");
    }

    #[test]
    fn a_version_is_three_numbers() {
        for bad in ["0.8", "0.8.0.1", "v0.8.0", "0.8.x", "", "0..8", "0.8.+1"] {
            assert!(check_min_against(bad, "0.8.0").unwrap_err().contains("is not a version"), "{bad}");
        }
        assert!(check_min(TR3WAVE).is_ok());
    }
}
