//! The secret store Motif uses on this computer: the macOS Keychain, with
//! environment variables as a fallback (`ANTHROPIC_API_KEY` stands in for
//! the default Claude item). On other systems only environment variables
//! are available.

use crate::{EnvSecrets, SecretRef, SecretStore, SecretWriter};

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemSecrets;

impl SecretStore for SystemSecrets {
    fn resolve(&self, secret: &SecretRef) -> Result<Option<String>, String> {
        #[cfg(target_os = "macos")]
        if let SecretRef::Keychain { service, account } = secret {
            if let Ok(bytes) = security_framework::passwords::get_generic_password(service, account)
            {
                let key = String::from_utf8_lossy(&bytes).trim().to_string();
                if !key.is_empty() {
                    return Ok(Some(key));
                }
            }
        }
        EnvSecrets.resolve(secret)
    }
}

impl SystemSecrets {
    /// Whether a Keychain item exists, without returning it.
    pub fn has(&self, secret: &SecretRef) -> bool {
        matches!(self.resolve(secret), Ok(Some(_)))
    }
}

impl SecretWriter for SystemSecrets {
    fn store(&self, secret: &SecretRef, value: &str) -> Result<(), String> {
        let SecretRef::Keychain { service, account } = secret else {
            return Err("only Keychain items can be saved from Motif".into());
        };
        #[cfg(target_os = "macos")]
        {
            security_framework::passwords::set_generic_password(
                service,
                account,
                value.trim().as_bytes(),
            )
            .map_err(|e| e.to_string())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (service, account, value);
            Err("there is no keychain on this system; set an environment variable instead".into())
        }
    }

    fn forget(&self, secret: &SecretRef) -> Result<(), String> {
        let SecretRef::Keychain { service, account } = secret else {
            return Ok(());
        };
        #[cfg(target_os = "macos")]
        {
            match security_framework::passwords::delete_generic_password(service, account) {
                Ok(()) => Ok(()),
                // errSecItemNotFound: nothing to forget.
                Err(e) if e.code() == -25300 => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (service, account);
            Ok(())
        }
    }
}
