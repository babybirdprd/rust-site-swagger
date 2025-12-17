use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Har {
    pub log: Log,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Log {
    pub entries: Vec<Entry>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Entry {
    pub request: Request,
    pub response: Response,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Request {
    pub url: String,
    pub method: String,
    #[serde(rename = "queryString", default)]
    pub query_string: Vec<NameValuePair>,
    #[serde(default)]
    pub headers: Vec<NameValuePair>,
    #[serde(rename = "postData")]
    pub post_data: Option<PostData>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Response {
    pub status: u16,
    pub content: Content,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Content {
    #[serde(rename = "mimeType")]
    pub mime_type: String,
    pub text: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct NameValuePair {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct PostData {
    #[serde(rename = "mimeType")]
    pub mime_type: String,
    pub text: Option<String>,
}
