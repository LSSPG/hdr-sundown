use crate::switcher::{Display, Displays};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::LUID;

const GET_COLOR_INFO: i32 = 9;
const SET_COLOR_STATE: i32 = 10;
const GET_COLOR_INFO_2: i32 = 15; // Windows 11 24H2 and later
const SET_HDR_STATE: i32 = 16; // Windows 11 24H2 and later

#[repr(C)]
struct Packet<const N: usize> {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    data: [u32; N],
}

type Target = (LUID, u32);

fn header(kind: i32, size: usize, target: Target) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind),
        size: size as u32,
        adapterId: target.0,
        id: target.1,
    }
}

fn get<const N: usize>(kind: i32, target: Target) -> Option<[u32; N]> {
    let mut p = Packet { header: header(kind, size_of::<Packet<N>>(), target), data: [0; N] };
    (unsafe { DisplayConfigGetDeviceInfo(&mut p.header) } == 0).then_some(p.data)
}

fn hdr_on(target: Target) -> Option<bool> {
    if let Some(v2) = get::<4>(GET_COLOR_INFO_2, target) {
        return Some(v2[0] & 0x20 != 0); // highDynamicRangeUserEnabled
    }
    get::<3>(GET_COLOR_INFO, target).map(|v1| v1[0] & 0x2 != 0) // advancedColorEnabled
}

fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

fn active_targets() -> Vec<Target> {
    let (mut path_count, mut mode_count) = (0, 0);
    unsafe {
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count).0 != 0 {
            return Vec::new();
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        let result = QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        );
        if result.0 != 0 {
            return Vec::new();
        }
        paths.truncate(path_count as usize);
        paths.iter().map(|p| (p.targetInfo.adapterId, p.targetInfo.id)).collect()
    }
}

pub struct WindowsDisplays;

impl Displays for WindowsDisplays {
    type Target = Target;

    fn list(&self) -> Vec<Display<Target>> {
        let describe = |target| {
            let mut name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: header(
                    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME.0,
                    size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(),
                    target,
                ),
                ..Default::default()
            };
            if unsafe { DisplayConfigGetDeviceInfo(&mut name.header) } != 0 {
                return None;
            }
            Some(Display {
                path: text(&name.monitorDevicePath),
                name: text(&name.monitorFriendlyDeviceName),
                hdr_on: hdr_on(target)?,
                target,
            })
        };
        active_targets().into_iter().filter_map(describe).collect()
    }

    fn set_hdr(&self, display: &Display<Target>, on: bool) -> bool {
        [SET_HDR_STATE, SET_COLOR_STATE].into_iter().any(|kind| {
            let p = Packet { header: header(kind, size_of::<Packet<1>>(), display.target), data: [on as u32] };
            unsafe { DisplayConfigSetDeviceInfo(&p.header) == 0 }
        })
    }
}
