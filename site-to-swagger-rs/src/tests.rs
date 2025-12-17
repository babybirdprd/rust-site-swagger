#[cfg(test)]
mod tests {
    use crate::converter::{detect_dynamic_path, detect_segment_type, extract_tags_from_path};


    #[test]
    fn test_detect_segment_type() {
        assert_eq!(detect_segment_type("123"), ("integer", "123"));
        assert_eq!(detect_segment_type("123.45"), ("float", "123.45"));
        assert_eq!(detect_segment_type("abc"), ("none", "abc"));
        assert_eq!(detect_segment_type("550e8400-e29b-41d4-a716-446655440000"), ("uuid", "550e8400-e29b-41d4-a716-446655440000"));
    }

    #[test]
    fn test_detect_dynamic_path() {
        // Simple case
        let (path, params) = detect_dynamic_path("/api/users/123");
        assert_eq!(path, "/api/users/{usersId}");
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].name, "usersId");
        assert_eq!(params[0].schema.as_ref().unwrap().clone().get_type(), "integer");

        // UUID case
        let (path, params) = detect_dynamic_path("/api/items/550e8400-e29b-41d4-a716-446655440000");
        assert_eq!(path, "/api/items/{itemsId}");
        assert_eq!(params[0].schema.as_ref().unwrap().clone().get_type(), "string");

        // Multiple params
        let (path, params) = detect_dynamic_path("/api/users/123/posts/456");
        assert_eq!(path, "/api/users/{usersId}/posts/{postsId}");
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].name, "usersId");
        assert_eq!(params[1].name, "postsId");

        // Param at start (weird but possible)
        let (path, params) = detect_dynamic_path("/123/data");
        assert_eq!(path, "/{param1}/data");
        assert_eq!(params[0].name, "param1");
    }

    #[test]
    fn test_extract_tags_from_path() {
         // If "users" is the most common segment, and it is the last segment, it should return "Misc" because we look for the *next* segment as tag.
         // However, if logic is: we want to group BY users, maybe we should take "users" as tag?
         // But code says `indexOf + 1`. So it implies hierarchy. /users/{id}. Tag is {id}? No that makes no sense.
         // /api/users -> tag is "Misc".
         // /api/users/create -> tag is "create".
         assert_eq!(extract_tags_from_path("/api/users", "users"), vec!["Misc"]);

         // If we have /api/products/123. most common "products". index is 1. next is "123".
         // So tag is "123". This seems to be the logic.
         assert_eq!(extract_tags_from_path("/api/products/123", "products"), vec!["123"]);

         // If most common segment not found, fallback to first segment
         assert_eq!(extract_tags_from_path("/api/unknown", "users"), vec!["api"]);

         // If path is /api/users/create. "users" at 1. index+1=2. "create".
         assert_eq!(extract_tags_from_path("/api/users/create", "users"), vec!["create"]);
    }

    // Helper to inspect JsonSchema type
    impl crate::openapi::JsonSchema {
        fn get_type(&self) -> String {
             match self {
                 crate::openapi::JsonSchema::Simple { type_, .. } => type_.clone(),
                 crate::openapi::JsonSchema::Array { type_, .. } => type_.clone(),
                 crate::openapi::JsonSchema::Object { type_, .. } => type_.clone(),
             }
        }
    }
}
