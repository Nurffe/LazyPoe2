//! The desktop scale from the X resource database: `Xft.dpi`, the dots per inch every Xft
//! client renders fonts at. X11 itself has no scale factor to report, so HiDPI users set
//! `Xft.dpi` (KDE writes it into the `RESOURCE_MANAGER` property of the root window) and the
//! app zooms its webviews by `dpi / 96` to match.

/// The `Xft.dpi` value of an X resource string (the root's `RESOURCE_MANAGER` property), or
/// `None` when the property has no numeric `Xft.dpi` line. Lines other than `Xft.dpi:` are
/// ignored; anything that isn't a plain number counts as missing.
pub(crate) fn xft_dpi(resources: &str) -> Option<f64> {
    resources.lines().find_map(|line| {
        let value = line.strip_prefix("Xft.dpi:")?.trim();
        value.parse::<f64>().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_xft_dpi() {
        assert_eq!(xft_dpi("Xft.antialias:\t1\nXft.dpi:\t134\n"), Some(134.0));
        assert_eq!(xft_dpi("Xft.dpi: 96"), Some(96.0));
        assert_eq!(xft_dpi("Xcursor.size: 24\n"), None);
        assert_eq!(xft_dpi("Xft.dpi:\tabc\n"), None);
        assert_eq!(xft_dpi("Xft.dpi: 134.5"), Some(134.5));
        assert_eq!(xft_dpi("Xft.dpi: 134abc\n"), None); // not a number: missing, not 134
        assert_eq!(xft_dpi("Xft.dpiabc: 134\n"), None); // another resource, not Xft.dpi
    }
}
