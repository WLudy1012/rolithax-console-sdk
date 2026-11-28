@echo off
if exist "%~dp0rolithax-schema-sdk.exe" (
  "%~dp0rolithax-schema-sdk.exe" %*
) else (
  cargo run --locked --quiet --manifest-path "%~dp0..\Cargo.toml" -- %*
)
exit /b %errorlevel%
