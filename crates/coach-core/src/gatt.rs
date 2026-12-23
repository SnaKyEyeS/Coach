//! Bluetooth SIG assigned numbers used by Coach, as 16-bit UUIDs.
//!
//! The transport layer expands them to 128-bit UUIDs.

macro_rules! assigned {
    ($(#[$module_doc:meta])* $module:ident, $names:ident: $($(#[$doc:meta])? $id:ident = $value:literal, $name:literal;)*) => {
        $(#[$module_doc])*
        pub mod $module {
            $(
                #[doc = concat!($name, ".")]
                pub const $id: u16 = $value;
            )*
        }

        /// The standard name of an assigned number, if Coach knows it.
        #[must_use]
        pub fn $names(uuid: u16) -> Option<&'static str> {
            match uuid {
                $($value => Some($name),)*
                _ => None,
            }
        }
    };
}

assigned! {
    /// Service UUIDs.
    service, service_name:
    GENERIC_ACCESS = 0x1800, "Generic Access";
    GENERIC_ATTRIBUTE = 0x1801, "Generic Attribute";
    DEVICE_INFORMATION = 0x180A, "Device Information";
    HEART_RATE = 0x180D, "Heart Rate";
    BATTERY = 0x180F, "Battery";
    RUNNING_SPEED_AND_CADENCE = 0x1814, "Running Speed and Cadence";
    CYCLING_SPEED_AND_CADENCE = 0x1816, "Cycling Speed and Cadence";
    CYCLING_POWER = 0x1818, "Cycling Power";
    ENVIRONMENTAL_SENSING = 0x181A, "Environmental Sensing";
    USER_DATA = 0x181C, "User Data";
    FITNESS_MACHINE = 0x1826, "Fitness Machine";
}

assigned! {
    /// Characteristic UUIDs.
    characteristic, characteristic_name:
    DEVICE_NAME = 0x2A00, "Device Name";
    APPEARANCE = 0x2A01, "Appearance";
    PREFERRED_CONNECTION_PARAMETERS = 0x2A04, "Peripheral Preferred Connection Parameters";
    SERVICE_CHANGED = 0x2A05, "Service Changed";
    BATTERY_LEVEL = 0x2A19, "Battery Level";
    SYSTEM_ID = 0x2A23, "System ID";
    MODEL_NUMBER = 0x2A24, "Model Number String";
    SERIAL_NUMBER = 0x2A25, "Serial Number String";
    FIRMWARE_REVISION = 0x2A26, "Firmware Revision String";
    HARDWARE_REVISION = 0x2A27, "Hardware Revision String";
    SOFTWARE_REVISION = 0x2A28, "Software Revision String";
    MANUFACTURER_NAME = 0x2A29, "Manufacturer Name String";
    REGULATORY_CERTIFICATION = 0x2A2A, "IEEE 11073-20601 Regulatory Certification Data List";
    HEART_RATE_MEASUREMENT = 0x2A37, "Heart Rate Measurement";
    BODY_SENSOR_LOCATION = 0x2A38, "Body Sensor Location";
    HEART_RATE_CONTROL_POINT = 0x2A39, "Heart Rate Control Point";
    PNP_ID = 0x2A50, "PnP ID";
    CSC_MEASUREMENT = 0x2A5B, "CSC Measurement";
    CSC_FEATURE = 0x2A5C, "CSC Feature";
    SENSOR_LOCATION = 0x2A5D, "Sensor Location";
    CYCLING_POWER_MEASUREMENT = 0x2A63, "Cycling Power Measurement";
    CYCLING_POWER_VECTOR = 0x2A64, "Cycling Power Vector";
    CYCLING_POWER_FEATURE = 0x2A65, "Cycling Power Feature";
    CYCLING_POWER_CONTROL_POINT = 0x2A66, "Cycling Power Control Point";
    PRESSURE = 0x2A6D, "Pressure";
    TEMPERATURE = 0x2A6E, "Temperature";
    HUMIDITY = 0x2A6F, "Humidity";
    CENTRAL_ADDRESS_RESOLUTION = 0x2AA6, "Central Address Resolution";
    FITNESS_MACHINE_FEATURE = 0x2ACC, "Fitness Machine Feature";
    INDOOR_BIKE_DATA = 0x2AD2, "Indoor Bike Data";
    TRAINING_STATUS = 0x2AD3, "Training Status";
    SUPPORTED_SPEED_RANGE = 0x2AD4, "Supported Speed Range";
    SUPPORTED_INCLINATION_RANGE = 0x2AD5, "Supported Inclination Range";
    SUPPORTED_RESISTANCE_LEVEL_RANGE = 0x2AD6, "Supported Resistance Level Range";
    SUPPORTED_HEART_RATE_RANGE = 0x2AD7, "Supported Heart Rate Range";
    SUPPORTED_POWER_RANGE = 0x2AD8, "Supported Power Range";
    FITNESS_MACHINE_CONTROL_POINT = 0x2AD9, "Fitness Machine Control Point";
    FITNESS_MACHINE_STATUS = 0x2ADA, "Fitness Machine Status";
}
