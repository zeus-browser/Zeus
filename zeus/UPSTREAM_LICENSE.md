# Upstream / provenance

- 本家：https://github.com/zephium-browser/Zephium
- 基準SHA：1c4846cec9a9a0ab40ed45113d69a3f3c244d279
- 本体：MPL-2.0。変更ファイルのソース公開義務等を遵守し、LICENSEと由来を保持する。
- フィルター/uBO：GPL-3.0、CC BY-SAなど独立条件あり。vendorの個別NOTICEを確認。
- Zephiumブランド名・ロゴはMPLの対象外。
- Liminal自作コードはMIT。ただしTwitch/Zephium等のvendorコードは別条件。
- gzip/個人閲覧ログ/認証情報は移植しない。

Git：zeus/mainが開発ブランチ。upstreamはfetch専用でpush無効。外部Zeus originは未設定。初期cloneはdepth 1であり、大きな本家更新前に必要な履歴・差分・ライセンスを監査する。
