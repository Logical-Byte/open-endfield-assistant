import ui from '@nuxt/ui/vite';
import vue from '@vitejs/plugin-vue';
import { readFileSync } from 'node:fs';
import process from 'node:process';
import { fileURLToPath, URL } from 'node:url';
import type { Plugin } from 'vite';
import { defineConfig } from 'vite';
import { createHtmlPlugin } from 'vite-plugin-html';
import vueRouter from 'vue-router/vite';

import { parseStrictSemver } from './scripts/release/semver';
import { AppVariant } from './src/shared/types/app';

const host = process.env.TAURI_DEV_HOST;

// 从 resources 目录提供 favicon
function resourcesFavicon(): Plugin {
  const iconPath = fileURLToPath(new URL('./resources/icons/icon.ico', import.meta.url));
  const faviconUrl = '/favicon.ico';

  return {
    name: 'oea-resources-favicon',
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        if (req.url && req.url.split('?')[0] === faviconUrl) {
          res.setHeader('Content-Type', 'image/x-icon');
          res.end(readFileSync(iconPath));
          return;
        }
        next();
      });
    },
    generateBundle() {
      this.emitFile({
        type: 'asset',
        fileName: 'favicon.ico',
        source: readFileSync(iconPath),
      });
    },
  };
}

/**
 * 从 `crates/oea/tauri.conf.json` 读取应用版本，并用 semver 严格校验
 * （编译期注入，与打包产物版本保持一致）。
 */
function readAppVersion(): string {
  const config = JSON.parse(
    readFileSync(fileURLToPath(new URL('./crates/oea/tauri.conf.json', import.meta.url)), 'utf-8'),
  ) as { version?: string };
  if (!config.version) {
    throw new Error('`crates/oea/tauri.conf.json` 缺少 `version` 字段');
  }
  if (!parseStrictSemver(config.version)) {
    throw new Error(
      `\`crates/oea/tauri.conf.json\` 的 \`version\` 不是干净的 semver（如 \`0.1.0\`，不接受 \`v\` 前缀或构建元数据）: ${config.version}`,
    );
  }
  return config.version;
}

// https://vitejs.dev/config/
export default defineConfig(({ command }) => {
  const appVersion = readAppVersion();

  return {
    plugins: [
      resourcesFavicon(),
      vueRouter({
        dts: 'src/route-map.d.ts',
      }),
      vue(),
      ui({
        icon: {
          clientBundle: {
            // 同时扫描 Vue 模板和 TS 中的完整图标名称（例如 toast、对象映射）。
            scan: { globInclude: ['src/**/*.{vue,ts}'] },
          },
        },
        ui: {
          button: {
            defaultVariants: { size: 'sm' },
          },
          input: {
            defaultVariants: { size: 'sm' },
          },
          select: {
            defaultVariants: { size: 'sm' },
          },
          colors: {
            primary: 'pink',
            neutral: 'zinc',
          },
        },
      }),
      createHtmlPlugin({ minify: true }),
    ],

    define: {
      __OEA_VERSION__: JSON.stringify(appVersion),
      // command 是 Vite 的运行方式：开发服务器为 serve，产物构建为 build。
      // OEA dev 启动开发服务器，OEA release 构建前端产物，因此可在这里选择应用形态。
      __OEA_APP_VARIANT__: JSON.stringify(
        command === 'serve' ? AppVariant.Dev : AppVariant.Release,
      ),
    },

    resolve: {
      alias: {
        '@': fileURLToPath(new URL('./src', import.meta.url)),
      },
    },

    // Vite options for OEA dev and OEA release.
    //
    // 1. prevent Vite from obscuring rust errors
    clearScreen: false,
    // 2. tauri expects a fixed port, fail if that port is not available
    server: {
      port: 1420,
      strictPort: true,
      host: host || false,
      hmr: host
        ? {
            protocol: 'ws',
            host,
            port: 1421,
          }
        : undefined,
      watch: {
        // 3. tell Vite to ignore watching `crates/oea`
        // `cache/` 里有 WebView2 与云游戏浏览器的运行期文件，被进程锁住时 watch 会直接报错。
        ignored: ['**/crates/**', '**/target/**', '**/EBWebView/**', '**/cache/**'],
      },
    },
  };
});
