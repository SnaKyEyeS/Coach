//! Names and readable values for what a peripheral exposes.

use coach_core::codec::CodecError;
use coach_core::codec::battery::BatteryLevel;
use coach_core::codec::cycling_power::{CyclingPowerFeature, CyclingPowerMeasurement};
use coach_core::codec::device_information::parse_string;
use coach_core::codec::environmental::Temperature;
use coach_core::codec::ftms::{
    ControlPointResponse, FitnessMachineFeature, FitnessMachineStatus, IndoorBikeData,
    SupportedPowerRange,
};
use coach_core::codec::heart_rate::HeartRateMeasurement;
use coach_core::gatt::{characteristic as ch, characteristic_name, service_name};
use coach_devices::transport::short_uuid;
use uuid::Uuid;

/// Vendor UUIDs worth recognising in a dump.
// UNVERIFIED: taken from third-party projects, not from the vendors.
const VENDOR: [(u128, &str); 4] = [
    (
        0xA026_E005_0A7D_4AB3_97FA_F150_0F9F_EB8B,
        "Wahoo trainer control",
    ),
    (
        0xFB00_5C80_02E7_F387_1CAD_8ACD_2D8D_F0C8,
        "Polar measurement data",
    ),
    (
        0xFB00_5C81_02E7_F387_1CAD_8ACD_2D8D_F0C8,
        "Polar measurement control point",
    ),
    (
        0xFB00_5C82_02E7_F387_1CAD_8ACD_2D8D_F0C8,
        "Polar measurement data stream",
    ),
];

fn vendor_name(uuid: Uuid) -> Option<&'static str> {
    VENDOR
        .iter()
        .find(|(value, _)| *value == uuid.as_u128())
        .map(|&(_, name)| name)
}

fn labelled(uuid: Uuid, standard: fn(u16) -> Option<&'static str>) -> String {
    let short = short_uuid(uuid);
    let name = short.and_then(standard).or_else(|| vendor_name(uuid));
    let number = short.map_or_else(|| uuid.to_string(), |s| format!("0x{s:04X}"));
    match name {
        Some(name) => format!("{number} {name}"),
        None => number,
    }
}

/// A service UUID, with its name if known.
pub(crate) fn service(uuid: Uuid) -> String {
    labelled(uuid, service_name)
}

/// A characteristic UUID, with its name if known.
pub(crate) fn characteristic(uuid: Uuid) -> String {
    labelled(uuid, characteristic_name)
}

fn shown<T: std::fmt::Debug>(result: Result<T, CodecError>) -> String {
    match result {
        Ok(value) => format!("{value:?}"),
        Err(error) => format!("could not decode: {error}"),
    }
}

/// The decoded form of a value, if Coach has a codec for it.
pub(crate) fn value(uuid: Uuid, data: &[u8]) -> Option<String> {
    Some(match short_uuid(uuid)? {
        ch::HEART_RATE_MEASUREMENT => shown(HeartRateMeasurement::parse(data)),
        ch::CYCLING_POWER_MEASUREMENT => shown(CyclingPowerMeasurement::parse(data)),
        ch::CYCLING_POWER_FEATURE => {
            shown(CyclingPowerFeature::parse(data).map(|feature| feature.supported()))
        }
        ch::INDOOR_BIKE_DATA => shown(IndoorBikeData::parse(data)),
        ch::FITNESS_MACHINE_FEATURE => shown(FitnessMachineFeature::parse(data).map(|feature| {
            (
                ("reports", feature.machine_features()),
                ("accepts", feature.target_features()),
            )
        })),
        ch::SUPPORTED_POWER_RANGE => shown(SupportedPowerRange::parse(data)),
        ch::FITNESS_MACHINE_CONTROL_POINT => shown(ControlPointResponse::parse(data)),
        ch::FITNESS_MACHINE_STATUS => shown(FitnessMachineStatus::parse(data)),
        ch::TEMPERATURE => shown(Temperature::parse(data).map(|t| t.celsius())),
        ch::BATTERY_LEVEL => shown(BatteryLevel::parse(data)),
        ch::DEVICE_NAME
        | ch::MODEL_NUMBER
        | ch::SERIAL_NUMBER
        | ch::FIRMWARE_REVISION
        | ch::HARDWARE_REVISION
        | ch::SOFTWARE_REVISION
        | ch::MANUFACTURER_NAME => format!("{:?}", parse_string(data)),
        _ => return None,
    })
}
