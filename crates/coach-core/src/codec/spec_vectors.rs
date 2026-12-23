//! One or more payloads per codec, with flags and fields written out by hand
//! from the standard's layout tables, without any of the parsers' constants.

#![allow(clippy::unwrap_used)]

use super::battery::BatteryLevel;
use super::cycling_power::{
    BalanceReference, CrankRevolutionData, CyclingPowerFeature, CyclingPowerMeasurement,
    ExtremeAngles, Extremes, TorqueSource, WheelRevolutionData,
};
use super::device_information::parse_string;
use super::environmental::Temperature;
use super::ftms::{
    ControlPointCommand, ControlPointResponse, FitnessMachineFeature, FitnessMachineStatus,
    IndoorBikeData, ResultCode, SimulationParameters, StopOrPause, SupportedPowerRange,
};
use super::heart_rate::{HeartRateMeasurement, SensorContact};
use crate::units::{GradePercent, MetresPerSecond, Watts};

#[test]
fn heart_rate() {
    // Flags 0x1E: uint8 rate, contact supported and detected, energy, RR.
    let m = HeartRateMeasurement::parse(&[0x1E, 0x91, 0x34, 0x12, 0x9A, 0x01, 0xA0, 0x01]).unwrap();
    assert_eq!(m.bpm, 145);
    assert_eq!(m.contact, SensorContact::Detected);
    assert_eq!(m.energy_expended, Some(0x1234));
    assert_eq!(m.rr_intervals, [410, 416]);
}

#[test]
fn cycling_power_everything_present() {
    #[rustfmt::skip]
    let data = [
        0xFF, 0x1F,                          // flags: bits 0 to 12
        0x2C, 0x01,                          // power 300 W
        0x64,                                // balance 50 %
        0x20, 0x00,                          // torque 32/32 N m
        0x0A, 0x00, 0x00, 0x00, 0x00, 0x08,  // wheel: 10 revs at 2048
        0x05, 0x00, 0x00, 0x04,              // crank: 5 revs at 1024
        0x90, 0x01, 0x14, 0x00,              // force 400 / 20 N
        0x00, 0x05, 0x40, 0x00,              // torque 1280 / 64
        0x5A, 0xE0, 0x10,                    // angles: max 0x05A, min 0x10E
        0x0A, 0x00,                          // top dead spot 10
        0xBE, 0x00,                          // bottom dead spot 190
        0x2C, 0x01,                          // energy 300 kJ
    ];
    let m = CyclingPowerMeasurement::parse(&data).unwrap();
    assert_eq!(m.instantaneous_power, 300);
    assert_eq!(m.pedal_power_balance, Some(100));
    assert_eq!(m.balance_reference, BalanceReference::Left);
    assert_eq!(m.accumulated_torque, Some(32));
    assert_eq!(m.torque_source, TorqueSource::Crank);
    assert_eq!(
        m.wheel,
        Some(WheelRevolutionData {
            cumulative_revolutions: 10,
            last_event_time: 2048
        })
    );
    assert_eq!(
        m.crank,
        Some(CrankRevolutionData {
            cumulative_revolutions: 5,
            last_event_time: 1024
        })
    );
    assert_eq!(
        m.extreme_force,
        Some(Extremes {
            maximum: 400,
            minimum: 20
        })
    );
    assert_eq!(
        m.extreme_torque,
        Some(Extremes {
            maximum: 1280,
            minimum: 64
        })
    );
    assert_eq!(
        m.extreme_angles,
        Some(ExtremeAngles {
            maximum: 0x05A,
            minimum: 0x10E
        })
    );
    assert_eq!(m.top_dead_spot_angle, Some(10));
    assert_eq!(m.bottom_dead_spot_angle, Some(190));
    assert_eq!(m.accumulated_energy, Some(300));
    assert!(m.offset_compensation_indicator);
    // Feature bits 0, 3 and 7.
    let feature = CyclingPowerFeature::parse(&[0x89, 0, 0, 0]).unwrap();
    assert_eq!(
        feature.supported(),
        [
            "pedal power balance",
            "crank revolution data",
            "accumulated energy"
        ]
    );
}

#[test]
fn indoor_bike_data_everything_present() {
    #[rustfmt::skip]
    let data = [
        0xFE, 0x1F,              // flags: bit 0 clear (speed present), bits 1 to 12
        0xC4, 0x09,              // speed 25.00 km/h
        0x60, 0x09,              // average speed 24.00 km/h
        0xAA, 0x00,              // cadence 85 rpm
        0xA0, 0x00,              // average cadence 80 rpm
        0x10, 0x27, 0x00,        // distance 10000 m
        0x0A, 0x00,              // resistance, sint16
        0xD2, 0x00,              // power 210 W
        0xC8, 0x00,              // average power 200 W
        0x64, 0x00, 0x20, 0x03, 0x0D, // energy 100, 800 per hour, 13 per minute
        0x8C,                    // heart rate 140
        0x50,                    // MET 8.0
        0x58, 0x02,              // elapsed 600 s
        0x2C, 0x01,              // remaining 300 s
    ];
    let m = IndoorBikeData::parse(&data).unwrap();
    assert_eq!(m.instantaneous_speed, Some(2500));
    assert_eq!(m.average_speed, Some(2400));
    assert_eq!(m.instantaneous_cadence, Some(170));
    assert_eq!(m.average_cadence, Some(160));
    assert_eq!(m.total_distance, Some(10_000));
    assert_eq!(m.resistance_level, Some(10));
    assert_eq!(m.instantaneous_power, Some(210));
    assert_eq!(m.average_power, Some(200));
    assert_eq!(m.energy.map(|e| e.per_hour), Some(800));
    assert_eq!(m.heart_rate, Some(140));
    assert_eq!(m.metabolic_equivalent, Some(80));
    assert_eq!(m.elapsed_time, Some(600));
    assert_eq!(m.remaining_time, Some(300));
}

#[test]
fn control_point() {
    assert_eq!(
        ControlPointCommand::SetTargetPower(Watts(-1)).encode(),
        [0x05, 0xFF, 0xFF]
    );
    let road = SimulationParameters {
        wind_speed: MetresPerSecond(1.5),
        grade: GradePercent(-2.0),
        rolling_resistance: 0.005,
        wind_resistance: 0.6,
    };
    assert_eq!(
        ControlPointCommand::SetSimulation(road).encode(),
        [0x11, 0xDC, 0x05, 0x38, 0xFF, 50, 60]
    );
    let response = ControlPointResponse::parse(&[0x80, 0x07, 0x04]).unwrap();
    assert_eq!(
        (response.request, response.result),
        (7, ResultCode::OperationFailed)
    );
}

#[test]
fn status() {
    use FitnessMachineStatus as S;
    let cases: [(&[u8], S); 6] = [
        (&[0x01], S::Reset),
        (&[0x02, 0x02], S::StoppedOrPausedByUser(StopOrPause::Pause)),
        (&[0x03], S::StoppedBySafetyKey),
        (&[0x04], S::StartedOrResumedByUser),
        (&[0x08, 0xFA, 0x00], S::TargetPowerChanged(Watts(250))),
        (&[0xFF], S::ControlPermissionLost),
    ];
    for (bytes, expected) in cases {
        assert_eq!(S::parse(bytes).unwrap(), expected, "{bytes:?}");
    }
    let changed = S::parse(&[0x12, 0xE8, 0x03, 0xF4, 0x01, 40, 51]).unwrap();
    assert_eq!(
        changed,
        S::SimulationParametersChanged(SimulationParameters {
            wind_speed: MetresPerSecond(1.0),
            grade: GradePercent(5.0),
            rolling_resistance: 0.004,
            wind_resistance: 0.51,
        })
    );
}

#[test]
fn machine_feature_and_power_range() {
    // Machine: bits 1 and 14. Targets: bits 3 and 13.
    let f =
        FitnessMachineFeature::parse(&[0x02, 0x40, 0x00, 0x00, 0x08, 0x20, 0x00, 0x00]).unwrap();
    assert_eq!((f.machine, f.target_settings), (0x4002, 0x2008));
    let range = SupportedPowerRange::parse(&[0xF6, 0xFF, 0xD0, 0x07, 0x05, 0x00]).unwrap();
    assert_eq!(
        (range.minimum, range.maximum, range.increment),
        (Watts(-10), Watts(2000), 5)
    );
}

#[test]
fn simple_characteristics() {
    // 23.45 degrees Celsius.
    assert_eq!(Temperature::parse(&[0x29, 0x09]).unwrap().raw, 2345);
    assert_eq!(BatteryLevel::parse(&[0x64]).unwrap().percent, 100);
    assert_eq!(parse_string(&[0x48, 0x31, 0x30]), "H10");
}
