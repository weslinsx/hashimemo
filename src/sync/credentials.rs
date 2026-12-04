use keyring::{Entry, Error};

const SERVICE: &str = "com.wlx.hashimemo";
const USER: &str = "dufs";

fn entry() -> Result<Entry, String> {
    Entry::new(SERVICE, USER).map_err(|error| error.to_string())
}

pub fn save_token(token: &str) -> Result<(), String> {
    entry()?
        .set_password(token)
        .map_err(|error| error.to_string())
}

pub fn load_token() -> Result<Option<String>, String> {
    match entry()?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(Error::NoEntry) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub fn clear_token() -> Result<(), String> {
    match entry()?.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}
