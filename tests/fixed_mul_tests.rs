use little_weirdo::math::fixed_mul;

fn reference(a: i64, b: i64) -> i64 {
    ((i128::from(a) * i128::from(b)) >> 16).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

#[test]
fn fixed_mul_preserves_rounding_and_saturation_at_boundaries() {
    let values = [
        i64::MIN,
        i64::MIN + 1,
        -(1i64 << 62),
        -131_072,
        -65_537,
        -65_536,
        -1,
        0,
        1,
        65_535,
        65_536,
        131_072,
        1i64 << 62,
        i64::MAX - 1,
        i64::MAX,
    ];
    for a in values {
        for b in values {
            assert_eq!(fixed_mul(a, b), reference(a, b), "{a} * {b}");
        }
    }
}

#[test]
fn fixed_mul_matches_wide_reference_for_varied_operands() {
    let mut state = 0x395b_f13d_a721_6c08_u64;
    for _ in 0..50_000 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let a = state as i64;
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let b = state as i64;
        assert_eq!(fixed_mul(a, b), reference(a, b), "{a} * {b}");
        let coefficient = i64::from((state & 0x1ffff) as u32);
        assert_eq!(
            fixed_mul(coefficient, a >> 34),
            reference(coefficient, a >> 34)
        );
    }
}
