//! No parser may panic, whatever a device sends.

use proptest::prelude::*;

use super::battery::BatteryLevel;
use super::cycling_power::{CyclingPowerFeature, CyclingPowerMeasurement};
use super::environmental::Temperature;
use super::ftms::{
    ControlPointCommand, ControlPointResponse, FitnessMachineFeature, FitnessMachineStatus,
    IndoorBikeData, SupportedPowerRange,
};
use super::heart_rate::HeartRateMeasurement;

proptest! {
    #[test]
    fn parsers_never_panic(data in proptest::collection::vec(any::<u8>(), 0..64)) {
        let _ = HeartRateMeasurement::parse(&data).map(|m| m.readings());
        let _ = CyclingPowerMeasurement::parse(&data).map(|m| m.readings());
        let _ = CyclingPowerFeature::parse(&data).map(|m| m.supported());
        let _ = IndoorBikeData::parse(&data).map(|m| m.readings());
        let _ = ControlPointCommand::parse(&data);
        let _ = ControlPointResponse::parse(&data);
        let _ = FitnessMachineStatus::parse(&data);
        let _ = FitnessMachineFeature::parse(&data);
        let _ = SupportedPowerRange::parse(&data);
        let _ = Temperature::parse(&data).map(|m| m.readings());
        let _ = BatteryLevel::parse(&data);
        let _ = super::device_information::parse_string(&data);
    }
}
