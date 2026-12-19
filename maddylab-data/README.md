# MaddyLab Data Folder

This folder stores all user-specific data, configuration, and secrets for MaddyLab.
**It should never be committed to version control.**

## Folder Structure

`
maddylab-data/
├── .env                    # Environment variables (copy from .env.example)
├── .env.example            # Template for environment variables
├── .gitignore              # Ignore rules for this folder
├── config/
│   ├── settings.toml       # API keys, model config (copy from settings.toml.example)
│   └── settings.toml.example  # Template for settings
└── library/                # Notebook data (created automatically)
    └── README.md           # Library structure documentation
`

## Quick Setup

1. **Copy environment template:**
   `ash
   cp .env.example .env
   # Edit .env with your API keys and paths
   `

2. **Copy settings template:**
   `ash
   cp config/settings.toml.example config/settings.toml
   # Edit config/settings.toml with your API keys
   `

3. **Set environment variables** (or use a .env loader):
   `ash
   # Windows PowerShell
    = \"D:\\My-projects\\maddylab-data\\library\"
    = \"D:\\My-projects\\maddylab-data\\config\\settings.toml\"
   
   # Or source .env in your shell
   `

4. **Run MaddyLab:**
   `ash
   # From the main maddylab repo
   cargo run --bin maddylab-server
   # or
   cd ui && npm run dev
   `

## What Goes Where

| File/Folder | Purpose | Commit to Git? |
|-------------|---------|----------------|
| .env | Runtime secrets (API keys, tokens) | ❌ Never |
| config/settings.toml | Model config, API keys | ❌ Never |
| library/ | All notebook data | ❌ Never |
| .env.example | Template for .env | ✅ Yes |
| config/settings.toml.example | Template for settings | ✅ Yes |
| library/README.md | Documentation | ✅ Yes |

## Security Notes

- **Never** commit .env or config/settings.toml — they contain API keys
- The .gitignore in this folder prevents accidental commits
- Rotate API keys if accidentally exposed
- Use MADDYLAB_TOKEN to secure the web UI in production
