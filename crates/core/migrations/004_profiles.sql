CREATE TABLE model_profiles (
    id TEXT PRIMARY KEY,
    profile_json TEXT NOT NULL
);
CREATE TABLE local_provider_settings (
    key TEXT PRIMARY KEY,
    settings_json TEXT NOT NULL
);
