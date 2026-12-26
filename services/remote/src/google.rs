//! Optional Google OIDC. Authorization state travels through the provider.
//! The application keeps a separate poll secret, and the user must also
//! transfer the browser confirmation code before any account change.
use super::*;
use argon2::{Argon2, PasswordHash, PasswordVerifier};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use jwt_simple::prelude::{
    Audiences, RS256PublicKey, RSAPublicKeyLike, Token, VerificationOptions,
};
use serde::Deserialize;
use std::time::Duration;
use url::Url;

pub(super) const CALLBACK: &str = "/auth/google/callback";
const ISSUER: &str = "https://accounts.google.com";
const AUTHORIZATION: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const KEYS: &str = "https://www.googleapis.com/oauth2/v3/certs";

pub(super) struct Google {
    id: String,
    secret: String,
    callback: String,
    http: reqwest::Client,
}

pub(super) fn configure(
    directory: &mut Directory,
    id: String,
    path: &Path,
    root: &Path,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        directory.origin.starts_with("https://"),
        "Google sign-in requires HTTPS"
    );
    let path = path.canonicalize()?;
    let meta = path.metadata()?;
    anyhow::ensure!(
        meta.is_file() && !path.starts_with(root) && meta.len() <= 4096,
        "invalid Google secret file"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        anyhow::ensure!(
            meta.permissions().mode() & 0o077 == 0,
            "Google secret must be owner-only"
        );
    }
    let secret = fs::read_to_string(path)?.trim().to_owned();
    anyhow::ensure!(
        id.ends_with(".apps.googleusercontent.com")
            && id.len() < 256
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
            && secret.len() >= 16
            && secret.bytes().all(|b| b.is_ascii_graphic()),
        "invalid Google configuration"
    );
    let http = reqwest::Client::builder()
        .tls_backend_native()
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .build()?;
    directory.google = Some(Arc::new(Google {
        id,
        secret,
        callback: format!("{}{CALLBACK}", directory.origin),
        http,
    }));
    Ok(())
}

fn device(db: &Connection, bearer: Option<&str>) -> Result<devices::Claim> {
    let time = now();
    let (account, endpoint) = session(db, bearer.map(digest).as_deref(), time)?;
    devices::actor(db, &account, &endpoint.ok_or(Error::Forbidden)?, time)
}

fn verifier(db: &Connection, actor: &devices::Claim) -> Result<String> {
    db.query_row(
        "SELECT password FROM accounts WHERE id=?",
        [&actor.account],
        |r| r.get(0),
    )
    .map_err(unavailable)
}

pub(super) fn unlink(db: &Connection, account: &str) -> Result<()> {
    db.execute("DELETE FROM google_flows WHERE account=?1 OR subject IN (SELECT subject FROM google_links WHERE account=?1)",[account]).map_err(unavailable)?;
    db.execute("DELETE FROM google_links WHERE account=?", [account])
        .map_err(unavailable)?;
    db.execute(
        "DELETE FROM tokens WHERE account=? AND endpoint IS NULL",
        [account],
    )
    .map_err(unavailable)?;
    Ok(())
}

impl Directory {
    pub(super) fn google_call(
        &self,
        ip: IpAddr,
        bearer: Option<&str>,
        call: Call,
    ) -> Result<Reply> {
        let time = now();
        if matches!(call, Call::GoogleStatus) {
            let db = self.lock()?;
            let linked = if bearer.is_some() {
                let actor = device(&db, bearer)?;
                db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM google_links WHERE account=?)",
                    [actor.account],
                    |r| r.get(0),
                )
                .map_err(unavailable)?
            } else {
                false
            };
            return Ok(Reply::GoogleStatus {
                enabled: self.google.is_some(),
                linked,
            });
        }
        self.limit(format!("google:{ip}"), 30, time)?;
        let password = match &call {
            Call::GoogleBegin { link_password } => link_password.as_deref(),
            Call::GoogleUnlink { password } => Some(password.as_str()),
            _ => None,
        };
        let checked = if let Some(password) = password {
            let (actor, hash) = {
                let db = self.lock()?;
                let actor = device(&db, bearer)?;
                let hash = verifier(&db, &actor)?;
                (actor, hash)
            };
            self.limit(format!("google-link:{}", actor.account), 8, time)?;
            let parsed = PasswordHash::new(&hash).map_err(unavailable)?;
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .map_err(|_| Error::Unauthorized)?;
            Some(hash)
        } else {
            None
        };
        let mut db = self.lock()?;
        let actor = if let Some(hash) = checked {
            let actor = device(&db, bearer)?;
            if verifier(&db, &actor)? != hash {
                return Err(Error::Unauthorized);
            }
            Some(actor)
        } else {
            None
        };
        let time = now();
        db.execute("DELETE FROM google_flows WHERE expires<=?", [time])
            .map_err(unavailable)?;
        if matches!(call, Call::GoogleUnlink { .. }) {
            let tx = db.transaction().map_err(unavailable)?;
            unlink(&tx, &actor.ok_or(Error::Forbidden)?.account)?;
            tx.commit().map_err(unavailable)?;
            return Ok(Reply::Ok);
        }
        let google = self.google.as_ref().ok_or(Error::Unavailable)?;
        match call {
            Call::GoogleBegin { .. } => google.begin(&db, actor.as_ref(), time),
            Call::GoogleFinish { poll_secret, code } => {
                finish(&mut db, bearer, &poll_secret, &code, time)
            }
            _ => Err(Error::Invalid),
        }
    }
}

impl Google {
    fn begin(&self, db: &Connection, actor: Option<&devices::Claim>, time: u64) -> Result<Reply> {
        if db
            .query_row("SELECT count(*) FROM google_flows", [], |r| {
                r.get::<_, usize>(0)
            })
            .map_err(unavailable)?
            >= 512
        {
            return Err(Error::RateLimited);
        }
        let state = random();
        let poll_secret = random();
        let nonce = random();
        let verifier = random();
        let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
        let expires_at_ms = time + 300000;
        let mut url = Url::parse(AUTHORIZATION).map_err(unavailable)?;
        url.query_pairs_mut().extend_pairs([
            ("client_id", self.id.as_str()),
            ("redirect_uri", &self.callback),
            ("response_type", "code"),
            ("scope", "openid"),
            ("prompt", "select_account"),
            ("state", &state),
            ("nonce", &nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ]);
        db.execute("INSERT INTO google_flows(poll,state,nonce,verifier,account,endpoint,expires) VALUES(?,?,?,?,?,?,?)",
   params![digest(&poll_secret),digest(&state),nonce,verifier,actor.map(|a|&a.account),actor.map(|a|&a.endpoint),expires_at_ms]).map_err(unavailable)?;
        Ok(Reply::GoogleAuthorization {
            url: url.into(),
            poll_secret,
            expires_at_ms,
        })
    }
}

fn finish(
    db: &mut Connection,
    bearer: Option<&str>,
    secret: &str,
    code: &str,
    time: u64,
) -> Result<Reply> {
    let poll = digest(secret);
    let (account, endpoint, subject, confirmation) = db
        .query_row(
            "SELECT account,endpoint,subject,confirmation FROM google_flows
         WHERE poll=? AND expires>? AND attempts<5",
            params![poll, time],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()
        .map_err(unavailable)?
        .ok_or(Error::Expired)?;
    if let Some(account) = &account {
        let actor = device(db, bearer)?;
        if actor.account != *account || Some(actor.endpoint) != endpoint {
            return Err(Error::Forbidden);
        }
    }
    let (Some(subject), Some(confirmation)) = (subject, confirmation) else {
        return Ok(Reply::GoogleWaiting);
    };
    if digest(code) != confirmation {
        db.execute(
            "UPDATE google_flows SET attempts=attempts+1 WHERE poll=?",
            [poll],
        )
        .map_err(unavailable)?;
        return Err(Error::Unauthorized);
    }
    db.execute("DELETE FROM google_flows WHERE poll=?", [poll])
        .map_err(unavailable)?;
    if let Some(account) = account {
        if db
            .execute(
                "INSERT INTO google_links(account,subject) VALUES(?,?) ON CONFLICT DO NOTHING",
                params![account, subject],
            )
            .map_err(unavailable)?
            == 0
        {
            return Err(Error::Conflict);
        }
        Ok(Reply::Ok)
    } else {
        let id = db
            .query_row(
                "SELECT account FROM google_links WHERE subject=?",
                [subject],
                |r| r.get(0),
            )
            .optional()
            .map_err(unavailable)?
            .ok_or(Error::Forbidden)?;
        accounts::issue_account(db, id, None, time)
    }
}

struct Exchange {
    poll: String,
    nonce: String,
    verifier: String,
}

fn take_state(db: &Connection, state: &str) -> Result<Exchange> {
    let flow = db
        .query_row(
            "SELECT poll,nonce,verifier FROM google_flows WHERE state=? AND expires>?",
            params![digest(state), now()],
            |r| {
                Ok(Exchange {
                    poll: r.get(0)?,
                    nonce: r.get(1)?,
                    verifier: r.get(2)?,
                })
            },
        )
        .optional()
        .map_err(unavailable)?
        .ok_or(Error::Expired)?;
    db.execute(
        "UPDATE google_flows SET state=NULL,nonce=NULL,verifier=NULL WHERE poll=?",
        [&flow.poll],
    )
    .map_err(unavailable)?;
    Ok(flow)
}

fn complete(db: &Connection, poll: &str, subject: &str) -> Result<String> {
    let bytes = iroh::SecretKey::generate().to_bytes();
    let n = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let code = format!("{:08}", n % 100000000);
    let changed = db
        .execute(
            "UPDATE google_flows SET subject=?,confirmation=?
         WHERE poll=? AND expires>? AND confirmation IS NULL",
            params![subject, digest(&code), poll, now()],
        )
        .map_err(unavailable)?;
    if changed != 1 {
        return Err(Error::Expired);
    }
    Ok(code)
}

pub(super) async fn callback(directory: &Directory, ip: IpAddr, query: &str) -> Result<String> {
    let google = directory.google.as_ref().ok_or(Error::Unavailable)?;
    directory.limit(format!("google-callback:{ip}"), 30, now())?;
    if query.len() > 4096 {
        return Err(Error::Invalid);
    }
    let mut state = None;
    let mut code = None;
    let mut refused = false;
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "state" if state.is_none() => state = Some(v),
            "code" if code.is_none() => code = Some(v),
            "iss" if v == ISSUER => {}
            "error" if !refused => refused = true,
            "state" | "code" | "error" | "iss" => return Err(Error::Invalid),
            _ => {}
        }
    }
    let state = state.ok_or(Error::Invalid)?;
    let flow = take_state(&*directory.lock()?, &state)?;
    let result = match code {
        Some(code) if !refused && !code.is_empty() => exchange(google, &flow, &code).await,
        _ => Err(Error::Unauthorized),
    };
    let db = directory.lock()?;
    match result {
        Ok(subject) => complete(&db, &flow.poll, &subject),
        Err(error) => {
            db.execute("DELETE FROM google_flows WHERE poll=?", [flow.poll])
                .map_err(unavailable)?;
            Err(error)
        }
    }
}

async fn exchange(google: &Google, flow: &Exchange, code: &str) -> Result<String> {
    let token = google.http.post(TOKEN).form(&[
        ("client_id", google.id.as_str()),
        ("client_secret", &google.secret),
        ("redirect_uri", &google.callback),
        ("grant_type", "authorization_code"),
        ("code", code),
        ("code_verifier", &flow.verifier),
    ]);
    let (token, keys) = tokio::try_join!(
        fetch::<TokenResponse>(token),
        fetch::<Keys>(google.http.get(KEYS))
    )?;
    verify(&token.id_token, &keys, &google.id, &flow.nonce)
}

async fn fetch<T: serde::de::DeserializeOwned>(request: reqwest::RequestBuilder) -> Result<T> {
    let mut response = request.send().await.map_err(unavailable)?;
    if !response.status().is_success() {
        return Err(Error::Unauthorized);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(unavailable)? {
        if bytes.len() + chunk.len() > 65536 {
            return Err(Error::Invalid);
        }
        bytes.extend_from_slice(&chunk)
    }
    serde_json::from_slice(&bytes).map_err(unavailable)
}

#[derive(Deserialize)]
struct TokenResponse {
    id_token: String,
}
#[derive(Deserialize)]
struct Keys {
    keys: Vec<Key>,
}
#[derive(Deserialize)]
struct Key {
    kid: String,
    kty: String,
    alg: String,
    r#use: String,
    n: String,
    e: String,
}
#[derive(Deserialize)]
struct Extra {
    azp: Option<String>,
}

fn verify(token: &str, keys: &Keys, id: &str, nonce: &str) -> Result<String> {
    if token.len() > 16384 {
        return Err(Error::Invalid);
    }
    let metadata = Token::decode_metadata(token).map_err(|_| Error::Unauthorized)?;
    if metadata.algorithm() != "RS256" {
        return Err(Error::Unauthorized);
    }
    let kid = metadata.key_id().ok_or(Error::Unauthorized)?;
    let jwk = keys
        .keys
        .iter()
        .find(|k| k.kid == kid && k.alg == "RS256" && k.r#use == "sig" && k.kty == "RSA")
        .ok_or(Error::Unauthorized)?;
    let key = RS256PublicKey::from_components(
        &B64.decode(&jwk.n).map_err(unavailable)?,
        &B64.decode(&jwk.e).map_err(unavailable)?,
    )
    .map_err(unavailable)?;
    let options = VerificationOptions {
        required_key_id: Some(kid.into()),
        required_nonce: Some(nonce.into()),
        allowed_issuers: Some([ISSUER.to_owned()].into()),
        allowed_audiences: Some([id.to_owned()].into()),
        time_tolerance: None,
        accept_future: false,
        ..Default::default()
    };
    let claims = key
        .verify_token::<Extra>(token, Some(options))
        .map_err(|_| Error::Unauthorized)?;
    if claims.audiences != Some(Audiences::AsString(id.into()))
        || claims.custom.azp.is_some_and(|azp| azp != id)
        || claims.issued_at.is_none()
        || claims.expires_at.is_none()
    {
        return Err(Error::Unauthorized);
    }
    let subject = claims.subject.ok_or(Error::Unauthorized)?;
    if subject.is_empty() || subject.len() > 255 || !subject.bytes().all(|c| c.is_ascii_graphic()) {
        return Err(Error::Unauthorized);
    }
    Ok(subject)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jwt_simple::prelude::{Claims, Duration as JwtDuration, RS256KeyPair, RSAKeyPairLike};

    #[test]
    fn signed_identity_requires_issuer_audience_nonce_and_subject() {
        let pair = RS256KeyPair::generate(2048)
            .unwrap()
            .with_key_id("test-key");
        let components = pair.public_key().to_components();
        let keys = Keys {
            keys: vec![Key {
                kid: "test-key".into(),
                alg: "RS256".into(),
                r#use: "sig".into(),
                kty: "RSA".into(),
                n: B64.encode(components.n),
                e: B64.encode(components.e),
            }],
        };
        let token = |issuer: &str, subject: &str, azp: &str| {
            let claims = Claims::with_custom_claims(
                serde_json::json!({"azp":azp,"email":"untrusted@example.test"}),
                JwtDuration::from_secs(300),
            )
            .with_issuer(issuer)
            .with_subject(subject)
            .with_nonce("nonce")
            .with_audience("client");
            pair.sign(claims).unwrap()
        };
        let good = token(ISSUER, "12345", "client");
        assert_eq!(verify(&good, &keys, "client", "nonce").unwrap(), "12345");
        assert!(verify(&good, &keys, "wrong", "nonce").is_err());
        assert!(verify(&good, &keys, "client", "wrong").is_err());
        for bad in [
            token("https://evil.test", "12345", "client"),
            token(ISSUER, "", "client"),
            token(ISSUER, "12345", "other"),
        ] {
            assert!(verify(&bad, &keys, "client", "nonce").is_err());
        }
        let mut damaged = good.into_bytes();
        let pos = damaged.iter().rposition(|c| *c == b'.').unwrap() + 1;
        damaged[pos] = if damaged[pos] == b'A' { b'B' } else { b'A' };
        assert!(
            verify(
                std::str::from_utf8(&damaged).unwrap(),
                &keys,
                "client",
                "nonce"
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn password_link_confirmation_and_recovery_are_single_use() {
        let root = tempfile::tempdir().unwrap();
        let mut d = Directory::open(&root.path().join("private"), "https://bytebite.test").unwrap();
        let ip = IpAddr::from([127, 0, 0, 1]);
        assert!(matches!(
            d.handle(ip, None, Call::GoogleStatus),
            Ok(Reply::GoogleStatus {
                enabled: false,
                linked: false
            })
        ));
        d.google = Some(Arc::new(Google {
            id: "test".into(),
            secret: "unused".into(),
            callback: "https://bytebite.test/auth/google/callback".into(),
            http: reqwest::Client::builder()
                .tls_backend_native()
                .build()
                .unwrap(),
        }));
        let Reply::GoogleAuthorization {
            url, poll_secret, ..
        } = d
            .handle(
                ip,
                None,
                Call::GoogleBegin {
                    link_password: None,
                },
            )
            .unwrap()
        else {
            panic!()
        };
        let url = Url::parse(&url).unwrap();
        let state = url.query_pairs().find(|(k, _)| k == "state").unwrap().1;
        assert_eq!(
            callback(&d, ip, &format!("state={state}&error=access_denied")).await,
            Err(Error::Unauthorized)
        );
        assert!(matches!(
            d.handle(
                ip,
                None,
                Call::GoogleFinish {
                    poll_secret,
                    code: String::new()
                }
            ),
            Err(Error::Expired)
        ));
        let password = "synthetic password";
        let Reply::Account {
            account_id,
            recovery_code: Some(recovery_code),
            ..
        } = d
            .handle(
                ip,
                None,
                Call::Register {
                    username: "alpha".into(),
                    password: password.into(),
                },
            )
            .unwrap()
        else {
            panic!()
        };
        let token = {
            let db = d.lock().unwrap();
            db.execute("INSERT INTO devices(account,endpoint,host,label,last_seen) VALUES(?,'client',0,'phone',0)",[&account_id]).unwrap();
            db.execute(
                "INSERT INTO leases VALUES('client',?,?)",
                [now() + 45000, now()],
            )
            .unwrap();
            issue(&db, &account_id, Some("client"), now()).unwrap()
        };
        let link = |password: &str| Call::GoogleBegin {
            link_password: Some(password.into()),
        };
        assert!(matches!(
            d.handle(ip, Some(&token), link("wrong")),
            Err(Error::Unauthorized)
        ));
        let begin = |linking: bool| {
            let bearer = linking.then_some(token.as_str());
            let call = if linking {
                link(password)
            } else {
                Call::GoogleBegin {
                    link_password: None,
                }
            };
            let Reply::GoogleAuthorization {
                url, poll_secret, ..
            } = d.handle(ip, bearer, call).unwrap()
            else {
                panic!()
            };
            assert!(!url.contains(&poll_secret));
            let parsed = Url::parse(&url).unwrap();
            assert_eq!(parsed.origin().ascii_serialization(), ISSUER);
            let params = parsed.query_pairs().collect::<HashMap<_, _>>();
            assert_eq!(params["code_challenge_method"], "S256");
            let db = d.lock().unwrap();
            let flow = take_state(&db, &params["state"]).unwrap();
            assert_eq!(
                B64.encode(Sha256::digest(flow.verifier.as_bytes())),
                params["code_challenge"]
            );
            assert!(matches!(
                take_state(&db, &params["state"]),
                Err(Error::Expired)
            ));
            let code = complete(&db, &flow.poll, "12345").unwrap();
            Call::GoogleFinish { poll_secret, code }
        };
        let finish = begin(true);
        assert!(matches!(
            d.handle(ip, None, finish.clone()),
            Err(Error::Unauthorized)
        ));
        assert!(matches!(
            d.handle(ip, Some(&token), finish.clone()),
            Ok(Reply::Ok)
        ));
        assert!(matches!(
            d.handle(ip, Some(&token), finish),
            Err(Error::Expired)
        ));
        assert!(
            matches!(d.handle(ip,None,begin(false)),Ok(Reply::Account{account_id:id,recovery_code:None,..}) if id==account_id)
        );
        let good = begin(false);
        let mut wrong = good.clone();
        if let Call::GoogleFinish { code, .. } = &mut wrong {
            *code = "incorrect".into();
        }
        for _ in 0..5 {
            assert!(matches!(
                d.handle(ip, None, wrong.clone()),
                Err(Error::Unauthorized)
            ));
        }
        assert!(matches!(d.handle(ip, None, good), Err(Error::Expired)));
        let stale = begin(false);
        d.handle(
            ip,
            Some(&token),
            Call::GoogleUnlink {
                password: password.into(),
            },
        )
        .unwrap();
        assert!(matches!(d.handle(ip, None, stale), Err(Error::Expired)));
        assert!(matches!(
            d.handle(ip, None, begin(false)),
            Err(Error::Forbidden)
        ));
        d.handle(ip, Some(&token), begin(true)).unwrap();
        d.handle(
            ip,
            None,
            Call::Recover {
                username: "alpha".into(),
                new_password: "new synthetic password".into(),
                recovery_code,
            },
        )
        .unwrap();
        assert!(matches!(
            d.handle(ip, None, begin(false)),
            Err(Error::Forbidden)
        ));
    }
}
