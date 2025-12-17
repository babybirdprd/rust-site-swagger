use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct OpenApi {
    pub openapi: String,
    pub info: Info,
    #[serde(rename = "externalDocs")]
    pub external_docs: Option<ExternalDocs>,
    pub servers: Vec<Server>,
    pub paths: HashMap<String, PathItem>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Info {
    pub title: String,
    pub version: String,
    pub description: Option<String>,
    pub contact: Option<Contact>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Contact {
    pub name: Option<String>,
    pub email: Option<String>,
    pub url: Option<String>,
    #[serde(rename = "x-twitter")]
    pub x_twitter: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ExternalDocs {
    pub description: Option<String>,
    pub url: String,
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq)]
pub struct Server {
    pub url: String,
}

pub type PathItem = HashMap<String, Operation>;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Operation {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
    #[serde(rename = "requestBody", skip_serializing_if = "Option::is_none")]
    pub request_body: Option<RequestBody>,
    pub responses: HashMap<String, ResponseObject>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Parameter {
    pub name: String,
    #[serde(rename = "in")]
    pub in_: String, // "query", "header", "path", "cookie"
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<JsonSchema>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RequestBody {
    pub content: HashMap<String, MediaType>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ResponseObject {
    pub description: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub content: HashMap<String, MediaType>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct MediaType {
    pub schema: JsonSchema,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example: Option<Value>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(untagged)]
pub enum JsonSchema {
    Simple {
        #[serde(rename = "type")]
        type_: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        default: Option<String>,
    },
    Array {
        #[serde(rename = "type")]
        type_: String, // "array"
        items: Box<JsonSchema>,
    },
    Object {
        #[serde(rename = "type")]
        type_: String, // "object"
        #[serde(default, skip_serializing_if = "HashMap::is_empty")]
        properties: HashMap<String, JsonSchema>,
    },
}
