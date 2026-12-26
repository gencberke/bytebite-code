//! Direct browser-to-host QUIC streams over the operator's private relay.
//! Never consult a public lookup service or accept an unpinned peer.
use bytebite_code_remote_wire::{
    ALPN, BULK_PRIORITY, BULK_THRESHOLD, MAX_REQUEST, MAX_RESPONSE, decode_response,
};
use iroh::{
    Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, SecretKey,
    endpoint::{Connection, presets},
};
use wasm_bindgen::prelude::*;
use zeroize::Zeroizing;

fn disconnected() -> JsValue {
    JsValue::from_str("The connection to this computer was interrupted.")
}

#[wasm_bindgen]
pub struct Identity(SecretKey);

#[wasm_bindgen]
impl Identity {
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: Vec<u8>) -> Result<Identity, JsValue> {
        let bytes = Zeroizing::new(bytes);
        let secret: &[u8; 32] = bytes
            .as_slice()
            .try_into()
            .map_err(|_| JsValue::from_str("Invalid device key."))?;
        Ok(Self(SecretKey::from_bytes(secret)))
    }

    pub fn id(&self) -> String {
        self.0.public().to_string()
    }

    pub fn sign(
        &self,
        origin: &str,
        account: &str,
        enroll: bool,
        challenge: &str,
    ) -> Result<String, JsValue> {
        let purpose = if enroll { "Enroll" } else { "Renew" };
        let expected = format!(
            "ByteBite directory proof v1\n{origin}\n{account}\n{}\nClient\n{purpose}\n",
            self.id()
        );
        if challenge.len() > 2048
            || !challenge.strip_prefix(&expected).is_some_and(|nonce| {
                nonce.len() >= 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit())
            })
        {
            return Err(JsValue::from_str("Invalid authentication challenge."));
        }
        Ok(hex::encode(self.0.sign(challenge.as_bytes()).to_bytes()))
    }

    /// The one relay connection of this key. A relay delivers to a single
    /// endpoint per key, so every computer is reached from the same line.
    pub async fn open(&self, origin: &str) -> Result<Line, JsValue> {
        let relay: RelayUrl = origin
            .parse()
            .map_err(|_| JsValue::from_str("Invalid gateway."))?;
        let endpoint = Endpoint::builder(presets::Minimal)
            .secret_key(self.0.clone())
            .relay_mode(RelayMode::custom([relay.clone()]))
            .bind()
            .await
            .map_err(|_| disconnected())?;
        Ok(Line { endpoint, relay })
    }
}

#[wasm_bindgen]
pub struct Line {
    endpoint: Endpoint,
    relay: RelayUrl,
}

#[wasm_bindgen]
impl Line {
    pub async fn connect(&self, host: &str) -> Result<Session, JsValue> {
        let peer: EndpointId = host
            .parse()
            .map_err(|_| JsValue::from_str("Invalid computer identity."))?;
        self.endpoint
            .connect(
                EndpointAddr::new(peer).with_relay_url(self.relay.clone()),
                ALPN,
            )
            .await
            .map(Session)
            .map_err(|_| disconnected())
    }

    pub async fn close(&self) {
        self.endpoint.close().await;
    }
}

/// One computer. Closing it leaves the others on the line alone.
#[wasm_bindgen]
pub struct Session(Connection);

#[wasm_bindgen]
impl Session {
    pub async fn exchange(&self, data: Vec<u8>) -> Result<Vec<u8>, JsValue> {
        if data.len() > MAX_REQUEST {
            return Err(JsValue::from_str("This request is too large."));
        }
        let (mut send, mut recv) = self.0.open_bi().await.map_err(|_| disconnected())?;
        if data.len() >= BULK_THRESHOLD {
            let _ = send.set_priority(BULK_PRIORITY);
        }
        send.write_all(&data).await.map_err(|_| disconnected())?;
        send.finish().map_err(|_| disconnected())?;
        let bytes = recv
            .read_to_end(MAX_RESPONSE)
            .await
            .map_err(|_| disconnected())?;
        decode_response(bytes).ok_or_else(disconnected)
    }

    pub fn close(&self) {
        self.0.close(0u32.into(), b"left");
    }
}
