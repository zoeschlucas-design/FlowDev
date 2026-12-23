use std::fs;
use std::path::Path;
use std::process::Command;

const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const EXPECTED_ICON_SIZES: [u32; 4] = [16, 32, 48, 256];

fn validate_ico(path: &Path) {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    assert!(
        bytes.len() >= 6 + 16 * EXPECTED_ICON_SIZES.len(),
        "{} is too small to be a multi-resolution ICO",
        path.display()
    );

    let reserved = u16::from_le_bytes([bytes[0], bytes[1]]);
    let ico_type = u16::from_le_bytes([bytes[2], bytes[3]]);
    let count = u16::from_le_bytes([bytes[4], bytes[5]]);
    assert_eq!(reserved, 0, "{} reserved header must be 0", path.display());
    assert_eq!(
        ico_type,
        1,
        "{} type header must be 1 (ICO)",
        path.display()
    );
    assert_eq!(
        count as usize,
        EXPECTED_ICON_SIZES.len(),
        "{} must contain {} resolutions",
        path.display(),
        EXPECTED_ICON_SIZES.len()
    );

    let mut last_end = 6 + 16 * EXPECTED_ICON_SIZES.len();
    for (i, &expected_dim) in EXPECTED_ICON_SIZES.iter().enumerate() {
        let entry = &bytes[6 + i * 16..6 + (i + 1) * 16];
        let w = if entry[0] == 0 { 256 } else { entry[0] as u32 };
        let h = if entry[1] == 0 { 256 } else { entry[1] as u32 };
        let bpp = u16::from_le_bytes([entry[6], entry[7]]);
        let payload_len = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let payload_off = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;

        assert_eq!(
            w,
            expected_dim,
            "{} entry {i} width mismatch",
            path.display()
        );
        assert_eq!(
            h,
            expected_dim,
            "{} entry {i} height mismatch",
            path.display()
        );
        assert_eq!(bpp, 32, "{} entry {i} must be 32-bit RGBA", path.display());
        assert!(
            payload_off >= last_end && payload_off + payload_len <= bytes.len(),
            "{} entry {i} payload bounds out of range",
            path.display()
        );
        last_end = payload_off + payload_len;

        let payload = &bytes[payload_off..payload_off + payload_len];
        assert!(
            payload.len() >= 24 && &payload[0..8] == PNG_SIG,
            "{} entry {i} must be a valid PNG payload",
            path.display()
        );
        assert_eq!(
            &payload[12..16],
            b"IHDR",
            "{} entry {i} missing IHDR chunk",
            path.display()
        );
        let png_w = u32::from_be_bytes([payload[16], payload[17], payload[18], payload[19]]);
        let png_h = u32::from_be_bytes([payload[20], payload[21], payload[22], payload[23]]);
        assert_eq!(
            png_w,
            expected_dim,
            "{} entry {i} PNG width mismatch",
            path.display()
        );
        assert_eq!(
            png_h,
            expected_dim,
            "{} entry {i} PNG height mismatch",
            path.display()
        );
    }
}

#[test]
fn windows_icons_are_valid_multi_resolution_icos() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["flow-app.ico", "flow-source.ico", "flow-bytecode.ico"] {
        validate_ico(&root.join("sdk/icons").join(name));
    }
}

#[test]
fn nsis_installer_registers_progids_context_menus_and_respects_user_choice() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let nsi = fs::read_to_string(root.join("sdk/setup.nsi")).expect("read sdk/setup.nsi");

    for required in [
        "Flow-${FLOW_VERSION}-Setup.exe",
        "Flow.SourceFile",
        "Flow.BytecodeFile",
        "Flow Source File",
        "Flow Bytecode File",
        "icons\\flow-app.ico",
        "icons\\flow-source.ico,0",
        "icons\\flow-bytecode.ico,0",
        "OpenWithProgids",
        "Software\\Flow\\Capabilities",
        "FileAssociations",
        "Software\\RegisteredApplications",
        "SystemFileAssociations\\.flow\\shell\\flow.run",
        "SystemFileAssociations\\.flow\\shell\\flow.check",
        "SystemFileAssociations\\.flow\\shell\\flow.compile",
        "SystemFileAssociations\\.flowb\\shell\\flow.run",
        "SystemFileAssociations\\.flowb\\shell\\flow.check",
        "SystemFileAssociations\\.flowb\\shell\\flow.disassemble",
        "shell\\open\\command",
        "flow-action.cmd",
        "path.ps1",
        "-Remove",
        "shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)",
        "WM_SETTINGCHANGE",
        "DeleteRegKey /ifempty",
    ] {
        assert!(
            nsi.contains(required),
            "sdk/setup.nsi missing required directive: {required}"
        );
    }

    // Never touch Windows 10/11 UserChoice registry keys.
    assert!(
        !nsi.to_ascii_lowercase().contains("userchoice"),
        "sdk/setup.nsi must never write or delete Explorer UserChoice keys"
    );

    // If makensis is installed on the host, also verify script version check.
    if let Ok(status) = Command::new("makensis").arg("-VERSION").status() {
        assert!(status.success(), "makensis found but returned non-zero");
    }
}

#[test]
fn windows_action_helper_handles_all_verbs_safely() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cmd = fs::read_to_string(root.join("sdk/windows/flow-action.cmd"))
        .expect("read sdk/windows/flow-action.cmd");

    assert!(cmd.contains("DisableDelayedExpansion"));
    for verb in [
        "open",
        "run",
        "check",
        "compile",
        "vm-run",
        "vm-check",
        "disassemble",
    ] {
        assert!(
            cmd.contains(&format!("==\"{verb}\"")),
            "flow-action.cmd missing handler for verb '{verb}'"
        );
    }
    assert!(cmd.contains("\"%FLOW_TARGET%\""));
}

#[test]
fn windows_installer_ci_tests_cover_windows_10_and_11() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ps1 = fs::read_to_string(root.join("sdk/test-windows-installer.ps1"))
        .expect("read sdk/test-windows-installer.ps1");
    let workflow = fs::read_to_string(root.join(".github/workflows/sdk.yml"))
        .expect("read .github/workflows/sdk.yml");

    for required in [
        "Flow-1.0.0-Setup.exe",
        "Flow.SourceFile",
        "Flow.BytecodeFile",
        "OpenWithProgids",
        "Capabilities",
        "RegisteredApplications",
        "SystemFileAssociations",
        "UserChoice",
        "rustc",
        "cargo",
        "uninstall.exe",
    ] {
        assert!(
            ps1.contains(required),
            "sdk/test-windows-installer.ps1 missing coverage for: {required}"
        );
    }

    assert!(
        workflow.contains("windows-2022"),
        "sdk.yml must test on windows-2022 (Windows 10)"
    );
    assert!(
        workflow.contains("windows-2025"),
        "sdk.yml must test on windows-2025 (Windows 11)"
    );
    assert!(
        workflow.contains("sdk/test-windows-installer.ps1"),
        "sdk.yml must execute sdk/test-windows-installer.ps1"
    );
}
