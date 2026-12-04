use std::error::Error;
use std::fmt::Display;
use std::str::FromStr;

use facet::Facet;

/// An email address, checked by the rule the browser uses for
/// `<input type="email">`.
///
/// The rule is WHATWG's "valid email address" (HTML 4.10.5.1.5), plus SMTP's
/// length limits: at most 64 characters before the `@`, 63 in each label of
/// the domain, and 320 in all. It is stricter than RFC 5322 in some ways (no
/// quoted local parts, no IP-literal domains, no non-ASCII) and looser in
/// others (dots anywhere before the `@`, a domain with no dot), on purpose:
/// it is the rule users meet in every browser, so an address the browser lets
/// through is one `Email` accepts, and the other way round.
///
/// The text is kept as typed, so `Ada@Example.org` and `ada@example.org` are
/// different `Email`s. Surrounding whitespace is refused, not trimmed; a form
/// trims before it calls [`Email::new`], as the browser does.
///
/// The `String` inside is private, so every `Email` has passed the check:
/// [`Email::new`] and [`FromStr`] run it, and so does facet, through
/// `#[facet(invariants)]`, whenever it builds one (facet-json reading a
/// model, say). Facet sees it as `transparent`, so it serializes as a plain
/// string.
///
/// `Ord` and `Hash` are there so a `BTreeSet<Email>` or a `HashSet<Email>`
/// works.
///
/// ```
/// use cet::Email;
///
/// let email = Email::new("ada@example.org")?;
/// assert_eq!(email.local(), "ada");
/// assert_eq!(email.domain(), "example.org");
/// assert!(Email::new("nope").is_err());
/// # Ok::<(), cet::EmailError>(())
/// ```
#[derive(Facet, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[facet(transparent, invariants = Email::is_valid)]
pub struct Email(String);

impl Email {
    /// The address in `email`, if it is a valid one.
    ///
    /// # Errors
    ///
    /// [`EmailError`] if `email` is not a valid address by the rule on
    /// [`Email`], including when it has whitespace around it.
    pub fn new(email: &str) -> Result<Email, EmailError> {
        if htmlmail::is_valid(email) {
            Ok(Email(email.to_string()))
        } else {
            Err(EmailError)
        }
    }

    /// The part before the `@`: `ada` in `ada@example.org`.
    pub fn local(&self) -> &str {
        self.split_at().0
    }

    /// The part after the `@`: `example.org` in `ada@example.org`.
    pub fn domain(&self) -> &str {
        self.split_at().1
    }

    fn split_at(&self) -> (&str, &str) {
        self.0.rsplit_once('@').expect("valid email has @")
    }

    /// The address as typed.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// The address as typed, as an owned `String`.
    pub fn into_string(self) -> String {
        self.0
    }

    fn is_valid(&self) -> bool {
        htmlmail::is_valid(&self.0)
    }
}

/// The same check as [`Email::new`], so `"ada@example.org".parse::<Email>()`
/// works.
impl FromStr for Email {
    type Err = EmailError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Email::new(s)
    }
}

/// The address as typed.
impl Display for Email {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Text that is not a valid [`Email`].
///
/// It carries nothing, because the rule does not say which part is wrong in a
/// way a user could act on. Its `Display` is the message a user sees:
/// "Enter an email address, like name@example.com."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmailError;

impl Display for EmailError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Enter an email address, like name@example.com.")
    }
}

impl Error for EmailError {}
