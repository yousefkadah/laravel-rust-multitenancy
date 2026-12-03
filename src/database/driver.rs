use laravel::db::Driver;

use crate::error::TenancyError;
use crate::support::string_enum;

string_enum! {
    /// The database servers tenant databases can live on.
    ///
    /// Each driver has one [`DatabaseManager`](crate::database::DatabaseManager), kept in the
    /// [`DatabaseManagerRegistry`](crate::database::DatabaseManagerRegistry).
    #[non_exhaustive]
    pub enum DatabaseDriver("database driver") {
        /// A SQLite file per tenant.
        Sqlite = "sqlite",
        /// A PostgreSQL database (or schema, see [`PostgresMode`](crate::database::PostgresMode))
        /// per tenant.
        Postgres = "postgres" | "pgsql" | "postgresql",
        /// A MySQL database per tenant.
        MySql = "mysql",
        /// A MariaDB database per tenant.
        MariaDb = "mariadb",
    }
}

impl TryFrom<Driver> for DatabaseDriver {
    type Error = TenancyError;

    fn try_from(driver: Driver) -> Result<Self, Self::Error> {
        match driver {
            Driver::Sqlite => Ok(Self::Sqlite),
            Driver::Postgres => Ok(Self::Postgres),
            Driver::MySql => Ok(Self::MySql),
            Driver::MariaDb => Ok(Self::MariaDb),
            #[allow(unreachable_patterns)]
            other => Err(TenancyError::UnsupportedDriver(format!("{other:?}"))),
        }
    }
}

impl From<DatabaseDriver> for Driver {
    fn from(driver: DatabaseDriver) -> Self {
        match driver {
            DatabaseDriver::Sqlite => Self::Sqlite,
            DatabaseDriver::Postgres => Self::Postgres,
            DatabaseDriver::MySql => Self::MySql,
            DatabaseDriver::MariaDb => Self::MariaDb,
        }
    }
}

impl DatabaseDriver {
    /// Quote a checked identifier for this driver.
    #[must_use]
    pub fn quote(self, name: &str) -> String {
        match self {
            Self::MySql | Self::MariaDb => format!("`{name}`"),
            Self::Sqlite | Self::Postgres => format!("\"{name}\""),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drivers_convert_and_quote() {
        assert_eq!(
            DatabaseDriver::try_from(Driver::Postgres),
            Ok(DatabaseDriver::Postgres)
        );
        assert_eq!(Driver::from(DatabaseDriver::MariaDb), Driver::MariaDb);
        assert_eq!(DatabaseDriver::MySql.quote("t"), "`t`");
        assert_eq!(DatabaseDriver::Postgres.quote("t"), "\"t\"");
        assert_eq!("pgsql".parse(), Ok(DatabaseDriver::Postgres));
    }
}
