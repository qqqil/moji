# 墨记 · Markdown 在线笔记

一个中文 Markdown 笔记工作台，包含实时预览、自动保存、搜索、置顶、导入导出，以及供 Agent 使用的 REST API。React 网页和 Agent 共用同一个 SQLite 数据库。

## 启动

要求 Node.js 22 或更高版本。

```bash
npm install
cp .env.example .env
npm run dev
```

- 网页：`http://localhost:5173`
- API：`http://localhost:3001/api`
- OpenAPI：`http://localhost:3001/api/openapi.json`

生产模式：

```bash
npm run build
npm start
```

生产模式下访问 `http://localhost:3001`，Express 会同时提供网页和 API。

## 配置

| 环境变量 | 默认值 | 说明 |
| --- | --- | --- |
| `PORT` | `3001` | Express 服务端口 |
| `HOST` | `0.0.0.0` | 监听地址 |
| `DATABASE_PATH` | `./data/notes.db` | SQLite 数据库位置 |
| `NOTES_API_TOKEN` | 空 | Agent 与网页共用的访问令牌 |

未配置 Token 仅适合本地开发。对局域网或公网提供服务时，务必设置足够长的随机 Token。网页首次收到 401 响应时会要求输入 Token，也可在「Agent API」弹窗中手动填写。

## Agent REST API

所有笔记接口均使用 JSON。配置 Token 后，每个笔记请求都需要：

```text
Authorization: Bearer <NOTES_API_TOKEN>
```

以下示例假设服务运行在 `http://localhost:3001`，并已将 Token 写入环境变量：

```bash
export NOTES_API_TOKEN="替换为你的令牌"
export API="http://localhost:3001/api"
```

### 列出或搜索笔记

```bash
curl "$API/notes" \
  -H "Authorization: Bearer $NOTES_API_TOKEN"

curl "$API/notes?query=会议纪要" \
  -H "Authorization: Bearer $NOTES_API_TOKEN"
```

响应：

```json
{
  "notes": [
    {
      "id": "6a9f...",
      "title": "会议纪要",
      "content": "## 今日结论",
      "pinned": false,
      "createdAt": "2026-11-03T08:00:00.000Z",
      "updatedAt": "2026-11-03T08:30:00.000Z"
    }
  ],
  "total": 1
}
```

结果按置顶优先、更新时间倒序排列，`query` 同时匹配标题和 Markdown 正文。

### 新建笔记

```bash
curl -X POST "$API/notes" \
  -H "Authorization: Bearer $NOTES_API_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "title": "Agent 的笔记",
    "content": "这篇笔记由 **Agent** 创建。",
    "pinned": false
  }'
```

创建成功返回 `201` 和 `{ "note": { ... } }`。所有字段均可选，空请求体会创建「未命名笔记」。

### 读取单篇笔记

```bash
curl "$API/notes/<笔记ID>" \
  -H "Authorization: Bearer $NOTES_API_TOKEN"
```

### 更新笔记

使用 `PATCH`，只传需要修改的字段：

```bash
curl -X PATCH "$API/notes/<笔记ID>" \
  -H "Authorization: Bearer $NOTES_API_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "content": "Agent 已更新正文。",
    "pinned": true
  }'
```

### 删除笔记

```bash
curl -X DELETE "$API/notes/<笔记ID>" \
  -H "Authorization: Bearer $NOTES_API_TOKEN"
```

删除成功返回 `204`，无响应体。

### 错误格式

```json
{
  "error": {
    "code": "NOTE_NOT_FOUND",
    "message": "未找到这篇笔记。"
  }
}
```

常见状态码：`400` 参数错误、`401` Token 无效、`404` 笔记不存在、`413` 请求体过大。标题最多 200 字符，正文最多 1,000,000 字符，JSON 请求体最大 2 MB。

## 数据与迁移

笔记默认保存在 `data/notes.db`。直接备份该文件即可迁移全部数据；网页工具栏也支持单篇 `.md` 导入与导出。刷新网页或点击刷新按钮，可获取 Agent 最新修改。
