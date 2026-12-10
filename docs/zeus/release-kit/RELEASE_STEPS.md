# Zeus v1.0 配布リポジトリ作成＆リリース手順（Soph1yzzz 向け）

対象リポジトリ: `https://github.com/Soph1yzzz/Zeus`（まずは Private で作成 → README・リリース確認後に Public 化）

---

## Step 1: 配布専用の非公開リポジトリ（`Soph1yzzz/Zeus`）を作成して README を確認

PowerShell で以下を実行すると、ローカルの一時ディレクトリから `README.md` / `README.ja.md` だけを **Private リポ** として作成・push できます：

```powershell
$distDir = "$env:TEMP\zeus-dist-repo"
Remove-Item -Recurse -Force $distDir -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $distDir | Out-Null
Copy-Item "C:\Zeusproject\docs\zeus\release-kit\README.md" "$distDir\README.md"
Copy-Item "C:\Zeusproject\docs\zeus\release-kit\README.ja.md" "$distDir\README.ja.md"

Set-Location $distDir
git init -b main
git add README.md README.ja.md
git commit -m "docs: initial Zeus Browser README (EN/JA)"
gh repo create Soph1yzzz/Zeus --private --source=. --remote=origin --push
```

> 作成後、ブラウザで `https://github.com/Soph1yzzz/Zeus` を開いて英語・日本語 README の見え方を確認できます。

---

## Step 2: Zeus 専用の自動アップデート署名鍵（`minisign`）を 1 回だけ生成

※ **秘密鍵（`zeus-updater.key`）は絶対に Git にコミットしないでください。** パスワードも控えておきます。

```powershell
New-Item -ItemType Directory -Force "$env:USERPROFILE\.tauri" | Out-Null
npx @tauri-apps/cli signer generate -w "$env:USERPROFILE\.tauri\zeus-updater.key"
```

実行後に表示される **Public key（`dWQ...` で始まる 1 行文字列）**（または `zeus-updater.key.pub` の中身）をコピーして、開発セッションで共有すれば `desktop/tauri.zeus-release.conf.json` へ組み込みます。

---

## Step 3: 公開準備が整ったら Public に切り替えてテスターへ配布

1. GitHub の `Soph1yzzz/Zeus` → **Settings → Danger Zone → Change repository visibility → Public** に変更（自動アップデートの `latest.json` 取得は Public 化後から動作します）。
2. リリースビルドで生成した 3 点（`Zeus_1.0.0_x64-setup.exe`, `Zeus_1.0.0_x64-setup.exe.sig`, `latest.json`）を `gh release create v1.0.0 ...` でアップロードし、SHA-256 ハッシュをリリースノートに記載して完了！
