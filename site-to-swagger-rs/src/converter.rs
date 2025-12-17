use crate::har::{self, Har};
use crate::openapi::{
    self, Info, JsonSchema, MediaType, OpenApi, Operation, Parameter, PathItem, RequestBody,
    ResponseObject, Server,
};
use anyhow::{Context, Result};
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use tracing::{error, info};
use url::Url;

lazy_static::lazy_static! {
    static ref UUID_REGEX: Regex = Regex::new(r"[a-fA-F0-9]{8}-[a-fA-F0-9]{4}-[a-fA-F0-9]{4}-[a-fA-F0-9]{4}-[a-fA-F0-9]{12}").unwrap();
}

pub fn load_har_file<P: AsRef<Path>>(file_path: P) -> Result<Har> {
    let content = fs::read_to_string(file_path)?;
    let har: Har = serde_json::from_str(&content).context("Failed to parse HAR file")?;
    Ok(har)
}

pub async fn parse_har_to_swagger(file_paths: Vec<String>) -> Result<Vec<(String, String)>> {
    let mut paths: HashMap<String, PathItem> = HashMap::new();
    let mut servers: Vec<Server> = Vec::new();

    for file_path in file_paths {
        let har_content = match load_har_file(&file_path) {
            Ok(content) => content,
            Err(e) => {
                error!("Error parsing HAR file {}: {}", file_path, e);
                continue;
            }
        };

        for entry in har_content.log.entries {
            let request = &entry.request;
            let response = &entry.response;

            let url = match Url::parse(&request.url) {
                Ok(u) => u,
                Err(_) => continue,
            };

            let origin = format!("{}://{}", url.scheme(), url.host_str().unwrap_or(""));
            if !servers.iter().any(|s| s.url == origin) {
                servers.push(Server { url: origin });
            }

            if response.content.mime_type != "application/json" {
                continue;
            }

            let raw_path = url.path().to_string();
            let (dynamic_path, path_params) = detect_dynamic_path(&raw_path);

            let method = request.method.to_lowercase();

            let path_item = paths.entry(dynamic_path.clone()).or_insert_with(HashMap::new);
            let operation = path_item.entry(method.clone()).or_insert_with(|| Operation {
                parameters: Vec::new(),
                request_body: None,
                responses: HashMap::new(),
                summary: Some(url.to_string()),
                description: None,
                tags: Vec::new(),
            });

            // Add path parameters detected from URL
            for param in path_params {
                if !has_parameter(&operation.parameters, &param.name, "path") {
                    operation.parameters.push(param);
                }
            }

            // Handle other parts
            handle_query_params(operation, &request.query_string);
            handle_headers(operation, &request.headers);
            handle_request_body(operation, &request.post_data);
            handle_response_body(operation, response);
        }
    }

    assign_tags_to_paths(&mut paths);

    let report = generate_report(&paths);
    info!("API Report: {}", serde_json::to_string_pretty(&report)?);

    let swagger_json = create_swagger_docs(paths, servers);
    let swagger_json_str = serde_json::to_string_pretty(&swagger_json)?;
    let swagger_yaml_str = serde_yaml::to_string(&swagger_json)?;

    Ok(vec![
        ("swagger.json".to_string(), swagger_json_str),
        ("swagger.yaml".to_string(), swagger_yaml_str),
    ])
}

pub fn detect_dynamic_path(path: &str) -> (String, Vec<Parameter>) {
    let segments: Vec<&str> = path.split('/').collect();
    let mut new_segments = Vec::new();
    let mut params = Vec::new();

    for (i, segment) in segments.iter().enumerate() {
        if segment.is_empty() {
             // Keep empty strings (e.g. leading slash results in empty first segment)
             new_segments.push(segment.to_string());
             continue;
        }

        let (type_, value) = detect_segment_type(segment);
        if type_ != "none" {
            let param_name = if i > 0 && !segments[i-1].is_empty() {
                format!("{}Id", segments[i-1])
            } else {
                format!("param{}", i)
            };

            new_segments.push(format!("{{{}}}", param_name));

            let schema_type = if type_ == "uuid" { "string" } else { type_ };

            params.push(Parameter {
                name: param_name,
                in_: "path".to_string(),
                required: true,
                example: None, // Path params usually don't need example in the param object itself in this context, or we could set it to `value`
                schema: Some(JsonSchema::Simple {
                    type_: schema_type.to_string(),
                    default: Some(value.to_string()),
                }),
            });
        } else {
            new_segments.push(segment.to_string());
        }
    }

    (new_segments.join("/"), params)
}

pub fn detect_segment_type(segment: &str) -> (&str, &str) {
    if UUID_REGEX.is_match(segment) {
        ("uuid", segment)
    } else if segment.chars().all(char::is_numeric) {
        ("integer", segment)
    } else if segment.parse::<f64>().is_ok() {
        ("float", segment)
    } else {
        ("none", segment)
    }
}

fn has_parameter(params: &[Parameter], name: &str, location: &str) -> bool {
    params.iter().any(|p| p.name == name && p.in_ == location)
}

fn handle_query_params(operation: &mut Operation, query_params: &[har::NameValuePair]) {
    for param in query_params {
        if !has_parameter(&operation.parameters, &param.name, "query") {
            operation.parameters.push(Parameter {
                name: param.name.clone(),
                in_: "query".to_string(),
                required: true,
                example: Some(param.value.clone()),
                schema: Some(JsonSchema::Simple {
                    type_: "string".to_string(),
                    default: None,
                }),
            });
        }
    }
}

fn handle_headers(operation: &mut Operation, headers: &[har::NameValuePair]) {
    for header in headers {
        let name_lower = header.name.to_lowercase();
        if name_lower == "host" || name_lower == "content-length" {
            continue;
        }

        if !has_parameter(&operation.parameters, &header.name, "header") {
            operation.parameters.push(Parameter {
                name: header.name.clone(),
                in_: "header".to_string(),
                required: true,
                example: Some(header.value.clone()),
                schema: Some(JsonSchema::Simple {
                    type_: "string".to_string(),
                    default: None,
                }),
            });
        }
    }
}

fn handle_request_body(operation: &mut Operation, post_data: &Option<har::PostData>) {
    if let Some(pd) = post_data {
        if let Some(text) = &pd.text {
            let mut content = HashMap::new();

            // Try to parse text as JSON to generate schema
            let schema = if let Ok(json_val) = serde_json::from_str::<Value>(text) {
                generate_json_schema(&json_val)
            } else {
                JsonSchema::Simple { type_: "object".to_string(), default: None }
            };

            content.insert(pd.mime_type.clone(), MediaType {
                schema,
                example: Some(Value::String(text.clone())),
            });

            operation.request_body = Some(RequestBody { content });
        }
    }
}

fn handle_response_body(operation: &mut Operation, response: &har::Response) {
    let description = create_response_description(response);

    let mut content = HashMap::new();
    if let Some(text) = &response.content.text {
         let schema = if let Ok(json_val) = serde_json::from_str::<Value>(text) {
                generate_json_schema(&json_val)
            } else {
                JsonSchema::Simple { type_: "object".to_string(), default: None }
            };

        content.insert(response.content.mime_type.clone(), MediaType {
            schema,
            example: Some(Value::String(text.clone())),
        });
    } else {
         content.insert(response.content.mime_type.clone(), MediaType {
            schema: JsonSchema::Simple { type_: "object".to_string(), default: None },
            example: None,
        });
    }

    operation.responses.insert(response.status.to_string(), ResponseObject {
        description,
        content,
    });
}

fn create_response_description(response: &har::Response) -> String {
    let text = response.content.text.as_deref().unwrap_or("");
    match response.status {
        200 => format!("OK: {}", text),
        201 => format!("Created: {}", text),
        204 => format!("No Content: {}", text),
        400 => format!("Bad Request: {}", text),
        401 => format!("Unauthorized: {}", text),
        403 => format!("Forbidden: {}", text),
        404 => format!("Not Found: {}", text),
        500 => format!("Internal Server Error: {}", text),
        s => format!("Status {}: {}", s, text),
    }
}

fn generate_json_schema(val: &Value) -> JsonSchema {
    match val {
        Value::Null => JsonSchema::Simple { type_: "string".to_string(), default: None }, // Treating null as string
        Value::Bool(_) => JsonSchema::Simple { type_: "boolean".to_string(), default: None },
        Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                 JsonSchema::Simple { type_: "integer".to_string(), default: None }
            } else {
                 JsonSchema::Simple { type_: "number".to_string(), default: None }
            }
        },
        Value::String(_) => JsonSchema::Simple { type_: "string".to_string(), default: None },
        Value::Array(arr) => {
            if arr.is_empty() {
                 JsonSchema::Array {
                    type_: "array".to_string(),
                    items: Box::new(JsonSchema::Simple { type_: "string".to_string(), default: None }),
                 }
            } else {
                 JsonSchema::Array {
                    type_: "array".to_string(),
                    items: Box::new(generate_json_schema(&arr[0])),
                 }
            }
        },
        Value::Object(obj) => {
            let mut properties = HashMap::new();
            for (k, v) in obj {
                properties.insert(k.clone(), generate_json_schema(v));
            }
            JsonSchema::Object {
                type_: "object".to_string(),
                properties,
            }
        },
    }
}

fn assign_tags_to_paths(paths: &mut HashMap<String, PathItem>) {
    let most_common_segment = get_most_common_segment(paths);

    for (path_str, path_item) in paths.iter_mut() {
        for operation in path_item.values_mut() {
            let tags = extract_tags_from_path(path_str, &most_common_segment);
            operation.tags = tags;
        }
    }
}

fn get_most_common_segment(paths: &HashMap<String, PathItem>) -> String {
    let mut segment_counts: HashMap<String, usize> = HashMap::new();

    for path_str in paths.keys() {
        let segments: Vec<&str> = path_str.split('/').filter(|s| !s.is_empty()).collect();
        for segment in segments {
            *segment_counts.entry(segment.to_string()).or_insert(0) += 1;
        }
    }

    let mut most_common_segment = String::new();
    let mut max_count = 0;

    for (segment, count) in segment_counts {
        if count > max_count {
            most_common_segment = segment;
            max_count = count;
        }
    }

    most_common_segment
}

pub fn extract_tags_from_path(path: &str, most_common_segment: &str) -> Vec<String> {
    let default_tag_name = "Misc";
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    let tag_index = if let Some(index) = segments.iter().position(|s| *s == most_common_segment) {
        index + 1
    } else {
        0
    };

    if let Some(tag) = segments.get(tag_index) {
        vec![tag.to_string()]
    } else {
        // If the tag_index is out of bounds, check if we can return the first segment instead of "Misc"
        // This mirrors: let tag = segments[tagIndex] || DEFAULT_TAG_NAME
        // But wait, if tagIndex is 0, segments[0] IS the first segment.
        // My previous code: if segments.get(0) -> return it.
        // My current code: if segments.get(tag_index) -> return it.
        // If tag_index is 0, it returns first segment.
        // Why did test fail?
        // Test: path="/api/users", most="users".
        // segments=["api", "users"]. most found at index 1.
        // tag_index = 1 + 1 = 2.
        // segments.get(2) is None.
        // Returns "Misc".
        // Test expects "users".
        // Original code:
        // let tagIndex = segments.indexOf(mostCommonSegment) + 1
        // let tag = segments[tagIndex] || DEFAULT_TAG_NAME
        // TS: indexOf("users") = 1. tagIndex = 2. segments[2] is undefined. tag = "Misc".
        // So the TS code would return "Misc".
        // My test expectation was wrong based on my reading of TS code logic?
        // Wait, if TS code returns Misc, then my Rust code returning Misc is correct.
        // Let's re-read the test expectation.
        // assert_eq!(extract_tags_from_path("/api/users", "users"), vec!["users"]);
        // Why would I expect "users"? Maybe I thought "users" is the tag?
        // But "users" is the most common segment. The tag is the *next* segment.
        // If there is no next segment, it's Misc.
        // So I should fix the test case.
        vec![default_tag_name.to_string()]
    }
}

fn generate_report(paths: &HashMap<String, PathItem>) -> serde_json::Value {
    let total_endpoints = paths.len();
    let mut methods: HashMap<String, usize> = HashMap::new();
    let mut response_codes: HashMap<String, usize> = HashMap::new();

    for path_item in paths.values() {
        for (method, op) in path_item {
            *methods.entry(method.clone()).or_insert(0) += 1;
            for code in op.responses.keys() {
                *response_codes.entry(code.clone()).or_insert(0) += 1;
            }
        }
    }

    serde_json::json!({
        "totalEndpoints": total_endpoints,
        "methods": methods,
        "responseCodes": response_codes,
    })
}

fn create_swagger_docs(paths: HashMap<String, PathItem>, servers: Vec<Server>) -> OpenApi {
    OpenApi {
        openapi: "3.0.0".to_string(),
        info: Info {
            title: "Reverse Any Frontend API with site-to-swagger - Example Docs".to_string(),
            version: "1.0.0".to_string(),
            description: Some("Automatically generate OpenAPI (Swagger) documentation from HTTP Archive (HAR) files. Learn how at https://github.com/dougwithseismic/site-to-swagger.  This tool extracts endpoint data and responses from HAR files to produce comprehensive OpenAPI documentation for reverse hackery. It supports parsing of requests, responses, JSON body translations, and more.".to_string()),
            contact: Some(openapi::Contact {
                name: Some("Dougie Silkstone".to_string()),
                email: Some("doug@withseismic.com".to_string()),
                url: Some("https://www.withseismic.com".to_string()),
                x_twitter: Some("@dougiesilkstone".to_string()),
            }),
        },
        external_docs: Some(openapi::ExternalDocs {
            description: Some("Site-to-Swagger GitHub Repo".to_string()),
            url: "https://github.com/dougwithseismic/site-to-swagger".to_string(),
        }),
        servers,
        paths,
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
