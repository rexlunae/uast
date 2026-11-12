/// An `std::io::Error`: its kind's name, its message, and the operating
/// system's error number when it came from one.
pub struct IoError {
    pub kind: String,
    pub message: String,
    pub code: Option<i32>,
}

impl IoError {
    pub fn of(error: &std::io::Error) -> Self {
        Self {
            kind: format!("{:?}", error.kind()),
            message: error.to_string(),
            code: error.raw_os_error(),
        }
    }
}
