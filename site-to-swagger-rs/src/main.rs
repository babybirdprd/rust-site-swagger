use axum::{
    routing::get,
    Router,
};
use std::net::SocketAddr;
use std::path::Path;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing::{info, error};
use site_to_swagger_rs::converter::parse_har_to_swagger;
use std::fs;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    // Process example.har on startup
    let example_path = "examples/example.har";
    if Path::new(example_path).exists() {
        info!("Processing {}", example_path);
        match parse_har_to_swagger(vec![example_path.to_string()]).await {
            Ok(results) => {
                for (filename, content) in results {
                    let output_path = format!("examples/{}", filename);
                    fs::write(&output_path, content)?;
                    info!("Generated {}", output_path);
                }
                info!("Swagger documentation generated from HAR file");
            },
            Err(e) => error!("Error generating Swagger documentation: {}", e),
        }
    } else {
        info!("Example file {} not found, skipping startup generation.", example_path);
    }

    let app = Router::new()
        .route("/", get(root))
        .route("/docs", get(docs))
        .route("/docs/swagger.json", get(swagger_json))
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive());

    let port = 5678;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    info!("Server listening on http://{}", addr);
    info!("Docs available at http://{}/docs", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn root() -> &'static str {
    "Hello from Axum with tracing and Swagger documentation!"
}

async fn swagger_json() -> axum::response::Result<String> {
    // Serve the generated swagger.json
    // Ideally we might want to regenerate it or serve from memory, but serving the file is fine matching original behavior
    let path = "examples/swagger.json";
    match fs::read_to_string(path) {
        Ok(content) => Ok(content),
        Err(_) => Err(axum::http::StatusCode::NOT_FOUND.into()),
    }
}

async fn docs() -> axum::response::Html<&'static str> {
    axum::response::Html(
        r#"<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <meta
      name="description"
      content="SwaggerUI"
    />
    <title>SwaggerUI</title>
    <link rel="stylesheet" href="https://unpkg.com/swagger-ui-dist@4.5.0/swagger-ui.css" />
  </head>
  <body>
  <div id="swagger-ui"></div>
  <script src="https://unpkg.com/swagger-ui-dist@4.5.0/swagger-ui-bundle.js" crossorigin></script>
  <script src="https://unpkg.com/swagger-ui-dist@4.5.0/swagger-ui-standalone-preset.js" crossorigin></script>
  <script>
    window.onload = () => {
      window.ui = SwaggerUIBundle({
        url: '/docs/swagger.json',
        dom_id: '#swagger-ui',
        presets: [
          SwaggerUIBundle.presets.apis,
          SwaggerUIStandalonePreset
        ],
        layout: "StandaloneLayout",
      });
    };
  </script>
  </body>
</html>
"#,
    )
}
