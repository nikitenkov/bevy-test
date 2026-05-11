pub fn assert_scalar_eq(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < f32::EPSILON);
}
