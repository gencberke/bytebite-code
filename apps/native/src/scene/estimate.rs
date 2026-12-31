//! Fast stand-ins for `sin`, `exp` and `powf`, each within a stated distance of the real function.
//! They only choose a glyph where that distance cannot change it (see `fields` and `figures`).
//! Written without calls or branches so that a loop over a row compiles to vector code.

/// Adding and subtracting this rounds an `f32` below 2^22 to a whole number.
const ROUND: f32 = 12_582_912.0;

/// `sin(x)` within 1e-6 for phases up to 100,000.
#[inline(always)]
pub(super) fn sine(x: f32) -> f32 {
    // Pi in parts short enough for their products with the half-turn count to be exact.
    const PI_HIGH: f32 = 3.140625;
    const PI_MIDDLE: f32 = 0.000_967_025_76;
    const PI_LOW: f32 = 6.278_33e-7;
    let shifted = x * std::f32::consts::FRAC_1_PI + ROUND;
    let turns = shifted - ROUND;
    let rest = x - turns * PI_HIGH - turns * PI_MIDDLE - turns * PI_LOW;
    let square = rest * rest;
    let sin = rest
        + rest
            * square
            * (-0.166_666_6
                + square * (0.008_333_079 + square * (-0.000_198_106_9 + square * 2.608_316e-6)));
    // An odd number of half turns flips the sign.
    f32::from_bits(sin.to_bits() ^ (shifted.to_bits() << 31))
}

/// `exp(-x)` within 1e-6 for `x` from zero up, and as closely in proportion a little below zero.
#[inline(always)]
pub(super) fn negative_exp(x: f32) -> f32 {
    let x = x.min(80.0);
    let shifted = x * std::f32::consts::LOG2_E + ROUND;
    let halvings = shifted - ROUND;
    let rest = x - halvings * std::f32::consts::LN_2;
    let series = 1.0
        - rest
            * (1.0
                - rest
                    * (0.5
                        - rest
                            * (1.0 / 6.0
                                - rest * (1.0 / 24.0 - rest * (1.0 / 120.0 - rest / 720.0)))));
    let halvings = shifted.to_bits().wrapping_sub(ROUND.to_bits());
    series * f32::from_bits(127u32.wrapping_sub(halvings) << 23)
}

/// `x.powf(0.6)` within 7e-5 from zero to 2: a polynomial in the fourth root of `x`, which bends
/// far less than the power itself.
#[inline(always)]
pub(super) fn bulge(x: f32) -> f32 {
    let root = x.sqrt().sqrt();
    root * (-0.006_655_681
        + root
            * (0.361_459_46
                + root
                    * (1.145_711_7
                        + root * (-0.859_624_56 + root * (0.468_514_3 - root * 0.109_437_87)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_stay_within_their_stated_distance() {
        let mut x = 0.0_f32;
        while x < 100_000.0 {
            for x in [x, -x] {
                assert!((sine(x) - x.sin()).abs() < 1e-6, "sine {x}");
            }
            x += 0.013 + x * 1e-5;
        }
        for at in 0..200_000 {
            let x = at as f32 * 0.001;
            assert!((negative_exp(x) - (-x).exp()).abs() < 1e-6, "exp {x}");
            let x = at as f32 / 100_000.0;
            assert!((bulge(x) - x.powf(0.6)).abs() < 7e-5, "bulge {x}");
        }
    }
}
