use super::*;

#[test]
fn test_inspection_panel_layout_default() {
    let default = InspectionPanelLayout::default();
    assert_eq!(default.width, 0.0);
    assert_eq!(default.background, Color::NONE);
    assert_eq!(default.border, Color::NONE);
}
