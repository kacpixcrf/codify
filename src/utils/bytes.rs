use crate::i18n::en::{UPDATE_BYTES_UNIT_GB, UPDATE_BYTES_UNIT_KB, UPDATE_BYTES_UNIT_MB};

const BYTES_PER_KILOBYTE: f64 = 1024.0;
const BYTE_UNITS: [&str; 3] = [
    UPDATE_BYTES_UNIT_KB,
    UPDATE_BYTES_UNIT_MB,
    UPDATE_BYTES_UNIT_GB,
];

pub fn format_byte_pair(current: u64, total: u64) -> String {
    let max_value = total.max(1) as f64;
    let raw_exponent = (max_value.ln() / BYTES_PER_KILOBYTE.ln()).floor() as isize;
    let exponent = raw_exponent.clamp(1, BYTE_UNITS.len() as isize) as usize;
    let divisor = BYTES_PER_KILOBYTE.powi(exponent as i32);
    let unit = BYTE_UNITS[exponent - 1];
    format!(
        "{:.2} / {:.2} {unit}",
        current as f64 / divisor,
        total as f64 / divisor
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_kilobytes_megabytes_and_gigabytes() {
        assert_eq!(format_byte_pair(512, 2048), "0.50 / 2.00 KB");
        assert_eq!(
            format_byte_pair(4 * 1024 * 1024, 16 * 1024 * 1024),
            "4.00 / 16.00 MB"
        );
        assert_eq!(
            format_byte_pair(1024 * 1024 * 1024, 2 * 1024 * 1024 * 1024),
            "1.00 / 2.00 GB"
        );
    }

    #[test]
    fn handles_zero_total_without_nan() {
        assert_eq!(format_byte_pair(0, 0), "0.00 / 0.00 KB");
    }
}
