//! Fitness Machine Service: the standard way to read and control a trainer.
//!
//! Layouts follow the Fitness Machine Service specification 1.0 (read from a
//! third-party copy) and, for Indoor Bike Data and Supported Power Range, the
//! GATT Specification Supplement.

mod control_point;
mod feature;
mod indoor_bike_data;
mod resistance;
mod status;

pub use control_point::{
    ControlPointCommand, ControlPointResponse, ResultCode, SimulationParameters, StopOrPause,
    op_code,
};
pub use feature::{FitnessMachineFeature, SupportedPowerRange};
pub use indoor_bike_data::{ExpendedEnergy, IndoorBikeData};
pub use resistance::{SupportedResistanceRange, TargetResistance};
pub use status::FitnessMachineStatus;
