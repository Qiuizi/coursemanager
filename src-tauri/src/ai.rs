use serde::{Deserialize, Serialize};
use std::{sync::Mutex, time::Duration};

const API: &str = "https://api.deepseek.com/chat/completions";
const MODELS: [AiModel; 2] = [
    AiModel {
        id: "deepseek-flash",
        label: "DeepSeek Flash",
    },
    AiModel {
        id: "deepseek-v4-pro",
        label: "DeepSeek V4 Pro",
    },
];
type R<T> = Result<T, String>;

#[derive(Default)]
pub struct AiState {
    key: Mutex<Option<String>>,
    request: Mutex<bool>,
}
struct RequestGuard<'a>(&'a Mutex<bool>);
impl Drop for RequestGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut busy) = self.0.lock() {
            *busy = false;
        }
    }
}

#[derive(Clone, Copy, Serialize)]
struct AiModel {
    id: &'static str,
    label: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatus {
    configured: bool,
    models: [AiModel; 2],
    default_model: &'static str,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    User,
    Assistant,
}

#[derive(Deserialize, Serialize)]
pub struct Message {
    role: Role,
    content: String,
}

#[derive(Serialize)]
pub struct Answer {
    text: String,
}

#[derive(Serialize)]
struct Completion<'a> {
    model: &'a str,
    messages: &'a [Message],
    thinking: Thinking,
    max_tokens: u32,
    stream: bool,
}

#[derive(Serialize)]
struct Thinking {
    r#type: &'static str,
}

#[derive(Deserialize)]
struct ProviderReply {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: ProviderMessage,
}

#[derive(Deserialize)]
struct ProviderMessage {
    content: Option<String>,
}

fn status(configured: bool) -> AiStatus {
    AiStatus {
        configured,
        models: MODELS,
        default_model: MODELS[0].id,
    }
}

#[tauri::command]
pub fn ai_status(state: tauri::State<'_, AiState>) -> R<AiStatus> {
    Ok(status(
        state.key.lock().map_err(|_| "设置暂不可用")?.is_some(),
    ))
}

#[tauri::command]
pub fn ai_set_key(state: tauri::State<'_, AiState>, key: String) -> R<AiStatus> {
    let key = key.trim();
    if !key.is_empty()
        && (key.len() < 8
            || key.len() > 256
            || !key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    {
        return Err("API Key 格式无效，请重新粘贴 DeepSeek Key。".into());
    }
    let mut slot = state.key.lock().map_err(|_| "设置暂不可用")?;
    *slot = (!key.is_empty()).then(|| key.to_owned());
    Ok(status(slot.is_some()))
}

fn build_request<'a>(model: &'a str, messages: &'a [Message]) -> R<Completion<'a>> {
    if !MODELS.iter().any(|m| m.id == model) {
        return Err("不支持该模型。".into());
    }
    if messages.is_empty() || messages.len() > 31 || messages.len() % 2 == 0 {
        return Err("对话轮数无效或过多，请清空后开始新的对话。".into());
    }
    let mut size = 0;
    for (i, m) in messages.iter().enumerate() {
        let role_ok = matches!((&m.role, i % 2), (Role::User, 0) | (Role::Assistant, 1));
        if !role_ok || m.content.trim().is_empty() || m.content.len() > 24_000 {
            return Err("对话内容过长或无效，请缩短后再试。".into());
        }
        size += m.content.len();
    }
    if size > 96_000 {
        return Err("历史内容过长，请开始新的对话。".into());
    }
    Ok(Completion {
        model,
        messages,
        thinking: Thinking { r#type: "disabled" },
        max_tokens: 2000,
        stream: false,
    })
}

fn decode(body: &[u8]) -> R<Answer> {
    let envelope: ProviderReply =
        serde_json::from_slice(body).map_err(|_| "DeepSeek 返回了无法读取的内容。")?;
    let text = envelope
        .choices
        .into_iter()
        .next()
        .and_then(|c| c.message.content)
        .filter(|s| !s.trim().is_empty())
        .ok_or("DeepSeek 没有返回正文，请重试。")?;
    Ok(Answer { text })
}

fn provider_error(code: u16) -> String {
    match code {
        400 | 422 => "DeepSeek 拒绝了这条请求，请缩短问题或换个模型。",
        401 | 403 => "DeepSeek 拒绝了 API Key，请检查有效性或账号权限。",
        402 => "DeepSeek 账户余额不足，请在官方控制台查看。",
        429 => "请求太频繁，请稍后再试。",
        500..=599 => "DeepSeek 服务暂不可用，请稍后再试。",
        _ => "DeepSeek 返回错误，请检查模型与网络配置。",
    }
    .into()
}

#[tauri::command]
pub async fn ai_chat(
    state: tauri::State<'_, AiState>,
    model: String,
    messages: Vec<Message>,
) -> R<Answer> {
    let request = build_request(&model, &messages)?;
    let key = state
        .key
        .lock()
        .map_err(|_| "设置暂不可用")?
        .clone()
        .ok_or("请先输入 DeepSeek API Key。")?;
    {
        let mut busy = state.request.lock().map_err(|_| "助手暂不可用")?;
        if *busy {
            return Err("上一条请求还未完成。".into());
        }
        *busy = true;
    }
    let _guard = RequestGuard(&state.request);
    send_request(API, key, request).await
}

async fn send_request(endpoint: &str, key: String, request: Completion<'_>) -> R<Answer> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|_| "无法初始化 HTTPS 请求。")?;
    let mut response = client
        .post(endpoint)
        .bearer_auth(key)
        .json(&request)
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "连接 DeepSeek 超时，请重试。"
            } else {
                "无法连接 DeepSeek，请检查网络。"
            }
        })?;
    if !response.status().is_success() {
        return Err(provider_error(response.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "读取 DeepSeek 响应失败。")?
    {
        if body.len() + chunk.len() > 512 * 1024 {
            return Err("DeepSeek 响应超出大小限制。".into());
        }
        body.extend_from_slice(&chunk);
    }
    decode(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_uses_documented_models_without_tools() {
        let messages = [Message {
            role: Role::User,
            content: "课程问题".into(),
        }];
        let req = build_request("deepseek-flash", &messages).unwrap();
        let json = serde_json::to_value(req).unwrap();
        assert_eq!(json["thinking"]["type"], "disabled");
        assert_eq!(json["messages"][0]["content"], "课程问题");
        assert!(json.get("tools").is_none());
        assert!(build_request("private-url", &messages).is_err());
    }
    #[test]
    fn checks_history_size_and_role() {
        let bad = [Message {
            role: Role::Assistant,
            content: "bad role".into(),
        }];
        assert!(build_request("deepseek-v4-pro", &bad).is_err());
        let huge = [Message {
            role: Role::User,
            content: "a".repeat(24_001),
        }];
        assert!(build_request("deepseek-v4-pro", &huge).is_err());
    }
    #[test]
    fn parses_only_assistant_content_and_reports_errors() {
        let body =
            br#"{"choices":[{"message":{"content":"answer","reasoning_content":"hidden"}}]}"#;
        assert_eq!(decode(body).unwrap().text, "answer");
        assert!(decode(br#"{"choices":[]}"#).is_err());
        assert!(provider_error(402).contains("余额"));
        assert!(provider_error(401).contains("API Key"));
    }
    #[test]
    fn http_fixture_checks_auth_and_provider_payload() {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/chat/completions", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut read = BufReader::new(&mut socket);
            let mut line = String::new();
            read.read_line(&mut line).unwrap();
            assert_eq!(line.trim_end(), "POST /chat/completions HTTP/1.1");
            let mut size = None;
            let mut auth = false;
            loop {
                line.clear();
                assert!(read.read_line(&mut line).unwrap() > 0);
                let line = line.trim().to_lowercase();
                if line.is_empty() {
                    break;
                }
                if let Some(n) = line.strip_prefix("content-length: ") {
                    size = Some(n.parse::<usize>().unwrap());
                }
                if line == "authorization: bearer synthetic-api-key" {
                    auth = true;
                }
            }
            assert!(auth);
            let mut input = vec![0; size.unwrap()];
            read.read_exact(&mut input).unwrap();
            let json: serde_json::Value = serde_json::from_slice(&input).unwrap();
            assert_eq!(json["model"], "deepseek-v4-pro");
            assert_eq!(json["messages"][0]["content"], "test");
            assert_eq!(json["max_tokens"], 2000);
            let fixture = r#"{"choices":[{"message":{"content":"fixture reply"}}]}"#;
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                fixture.len(),
                fixture
            )
            .unwrap();
        });
        let history = [Message {
            role: Role::User,
            content: "test".into(),
        }];
        let req = build_request("deepseek-v4-pro", &history).unwrap();
        let reply = tauri::async_runtime::block_on(send_request(
            &endpoint,
            "synthetic-api-key".into(),
            req,
        ))
        .unwrap();
        assert_eq!(reply.text, "fixture reply");
        server.join().unwrap();
    }
}
