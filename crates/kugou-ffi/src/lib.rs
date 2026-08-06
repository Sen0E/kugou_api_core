//! Stable C ABI surface. The asynchronous client API will be added in M1.

/// ABI version is independent from the package semantic version.
#[unsafe(no_mangle)]
pub extern "C" fn kg_abi_version() -> u32 {
    1
}

#[cfg(test)]
mod tests {
    #[test]
    fn abi_version_starts_at_one() {
        assert_eq!(super::kg_abi_version(), 1);
    }
}
