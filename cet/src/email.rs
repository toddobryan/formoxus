use std::error::Error;
use std::fmt::Display;
use std::str::FromStr;

use facet::Facet;

#[derive(Facet, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[facet(transparent, invariants = Email::is_valid)]
pub struct Email(String);

impl Email {
    pub fn new(email: &str) -> Result<Email, EmailError> {
        if htmlmail::is_valid(email) {
            Ok(Email(email.to_string()))
        } else {
            Err(EmailError)
        }
    }

    pub fn local(&self) -> &str {
        self.split_at().0
    }

    pub fn domain(&self) -> &str {
        self.split_at().1
    }

    fn split_at(&self) -> (&str, &str) {
        self.0.rsplit_once('@').expect("valid email has @")
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn into_string(self) -> String {
        self.0
    }

    fn is_valid(&self) -> bool {
        htmlmail::is_valid(&self.0)
    }
}

impl FromStr for Email {
    type Err = EmailError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Email::new(s)
    }
}

impl Display for Email {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmailError;

impl Display for EmailError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Enter an email address, like name@example.com.")
    }
}

impl Error for EmailError {}
