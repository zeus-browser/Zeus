//! The keys a frameless window's caption owns. WebView2 consumes them before
//! the window sees them, so the accelerator hook hands them over.

const VK_SPACE: u32 = 0x20;
const VK_F10: u32 = 0x79;
const VK_F11: u32 = 0x7a;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptionKey {
    /// F10: keyboard access to the caption buttons.
    Buttons,
    /// Alt+Space: the window's system menu.
    SystemMenu,
}

pub(crate) fn classify(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<CaptionKey> {
    match key {
        VK_F10 if !ctrl && !shift && !alt => Some(CaptionKey::Buttons),
        VK_SPACE if alt && !ctrl && !shift => Some(CaptionKey::SystemMenu),
        _ => None,
    }
}

pub(crate) fn is_bare_f11(key: u32, ctrl: bool, shift: bool, alt: bool, meta: bool) -> bool {
    key == VK_F11 && !(ctrl || shift || alt || meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f10_and_alt_space_belong_to_the_caption() {
        assert_eq!(
            classify(VK_F10, false, false, false),
            Some(CaptionKey::Buttons)
        );
        assert_eq!(
            classify(VK_SPACE, false, false, true),
            Some(CaptionKey::SystemMenu)
        );
    }

    #[test]
    fn other_chords_stay_with_the_page() {
        // Shift+F10 is the context-menu key; Ctrl+Alt+Space is not a menu chord.
        assert_eq!(classify(VK_F10, false, true, false), None);
        assert_eq!(classify(VK_F10, true, false, false), None);
        assert_eq!(classify(VK_F10, false, false, true), None);
        assert_eq!(classify(VK_SPACE, false, false, false), None);
        assert_eq!(classify(VK_SPACE, true, false, true), None);
        assert_eq!(classify(VK_SPACE, false, true, true), None);
        assert_eq!(classify(0x41, false, false, true), None);
    }

    #[test]
    fn chrome_forwarding_matches_only_unmodified_f11() {
        assert!(is_bare_f11(VK_F11, false, false, false, false));
        for (ctrl, shift, alt, meta) in [
            (true, false, false, false),
            (false, true, false, false),
            (false, false, true, false),
            (false, false, false, true),
        ] {
            assert!(!is_bare_f11(VK_F11, ctrl, shift, alt, meta));
        }
        for key in [VK_F10, VK_SPACE, 0x0d, 0x1b, 0x4c] {
            assert!(!is_bare_f11(key, false, false, false, false));
        }
    }
}
