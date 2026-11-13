export const openApiDocument = {
  openapi: '3.1.0',
  info: {
    title: '墨记 Agent API',
    version: '1.0.0',
    description: '用于 Agent 创建、搜索、读取、更新和删除 Markdown 笔记的 REST API。',
  },
  servers: [{ url: '/' }],
  components: {
    securitySchemes: {
      bearerAuth: { type: 'http', scheme: 'bearer' },
    },
    schemas: {
      Note: {
        type: 'object',
        required: ['id', 'title', 'content', 'pinned', 'createdAt', 'updatedAt'],
        properties: {
          id: { type: 'string', format: 'uuid' },
          title: { type: 'string', maxLength: 200 },
          content: { type: 'string', description: 'Markdown 正文' },
          pinned: { type: 'boolean' },
          createdAt: { type: 'string', format: 'date-time' },
          updatedAt: { type: 'string', format: 'date-time' },
        },
      },
      NoteInput: {
        type: 'object',
        properties: {
          title: { type: 'string', maxLength: 200 },
          content: { type: 'string', maxLength: 1000000 },
          pinned: { type: 'boolean' },
        },
      },
      Error: {
        type: 'object',
        properties: {
          error: {
            type: 'object',
            properties: {
              code: { type: 'string' },
              message: { type: 'string' },
            },
          },
        },
      },
    },
  },
  paths: {
    '/api/notes': {
      get: {
        summary: '列出或搜索笔记',
        security: [{ bearerAuth: [] }],
        parameters: [{
          name: 'query',
          in: 'query',
          required: false,
          description: '同时匹配标题和 Markdown 正文',
          schema: { type: 'string', maxLength: 200 },
        }],
        responses: {
          '200': { description: '笔记列表' },
          '401': { description: 'Token 无效' },
        },
      },
      post: {
        summary: '新建笔记',
        security: [{ bearerAuth: [] }],
        requestBody: {
          required: true,
          content: { 'application/json': { schema: { $ref: '#/components/schemas/NoteInput' } } },
        },
        responses: {
          '201': { description: '创建成功' },
          '400': { description: '参数错误' },
          '401': { description: 'Token 无效' },
        },
      },
    },
    '/api/notes/{id}': {
      parameters: [{
        name: 'id',
        in: 'path',
        required: true,
        schema: { type: 'string', format: 'uuid' },
      }],
      get: {
        summary: '读取单篇笔记',
        security: [{ bearerAuth: [] }],
        responses: {
          '200': { description: '笔记详情' },
          '404': { description: '笔记不存在' },
        },
      },
      patch: {
        summary: '更新笔记的部分字段',
        security: [{ bearerAuth: [] }],
        requestBody: {
          required: true,
          content: { 'application/json': { schema: { $ref: '#/components/schemas/NoteInput' } } },
        },
        responses: {
          '200': { description: '更新成功' },
          '400': { description: '参数错误' },
          '404': { description: '笔记不存在' },
        },
      },
      delete: {
        summary: '删除笔记',
        security: [{ bearerAuth: [] }],
        responses: {
          '204': { description: '删除成功' },
          '404': { description: '笔记不存在' },
        },
      },
    },
  },
};
