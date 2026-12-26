use bach_model::{ConnectorId, CrtcId, Mode, MonitorId};

use crate::fake::Fake;

pub fn mode(width: u32, height: u32) -> Mode {
    Mode {
        width,
        height,
        refresh_mhz: 60_000,
    }
}

pub fn monitors() -> Vec<(MonitorId, Vec<Mode>)> {
    vec![
        (MonitorId(1), vec![mode(2560, 1440), mode(1920, 1080)]),
        (MonitorId(2), vec![mode(1920, 1080), mode(1280, 720)]),
        (
            MonitorId(3),
            vec![mode(3840, 2160), mode(2560, 1440), mode(1920, 1080)],
        ),
        (MonitorId(4), vec![mode(1920, 1200)]),
        (MonitorId(5), vec![mode(1366, 768), mode(1024, 768)]),
    ]
}

pub fn fake(crtcs: u32, ports: &[u8]) -> Fake {
    let crtc_ids = (0..crtcs).map(CrtcId).collect();
    let ports = (1u32..)
        .zip(ports)
        .map(|(id, mask)| {
            let usable = (0..crtcs)
                .filter(|bit| mask.checked_shr(*bit).is_some_and(|m| m & 1 == 1))
                .map(CrtcId)
                .collect();
            (ConnectorId(id), usable)
        })
        .collect();
    Fake::new(crtc_ids, ports, monitors())
}

#[cfg(test)]
mod tests {
    use bach_model::{ConnectorId, CrtcId};

    use super::fake;

    #[test]
    fn a_mask_reaches_only_its_eight_crtcs() {
        let fake = fake(10, &[0b1000_0001]);
        assert_eq!(fake.crtc_count(), 10);
        assert_eq!(fake.possible(ConnectorId(1)), [CrtcId(0), CrtcId(7)]);
    }
}
