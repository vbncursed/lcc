# Фронтенд калькулятора СЖЦ

React 19 + Vite 8 + Tailwind 4 + TypeScript 7 (нативный), Yarn 4.18.1, Node 26 (целевая версия, `.nvmrc`; генератор heyapi требует Node >=22.18). Структура FSD, подробности в `docs/superpowers/specs/2026-10-26-frontend-design.md`.

## Структура (FSD)

Слои сверху вниз: `app -> pages -> widgets -> features -> entities -> shared`; импорт только вниз и только через `index.ts` слайса.

| Слой       | Слайсы                                                                                                                                                                                               |
| ---------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `app`      | провайдеры (query, `MotionConfig`), защита маршрутов (`RequireAuth`, `RequireRole`, `GuestOnly`), ленивые маршруты, токены и стили, `zod-config`                                                     |
| `pages`    | `login`, `calculator`, `matrix` (заглушка), `admin-users`, `forbidden`, `not-found`, `ui-kit` (только в dev)                                                                                         |
| `widgets`  | `app-header`, `calc-form`, `calc-result`, `mobile-bar`, `users-table`, `create-user-panel`                                                                                                           |
| `features` | `auth-login`, `auth-logout`, `calc-run`, `calc-export`, `calc-reset`, `matrix-open`, `user-create`, `user-actions`, `user-list-filter`                                                               |
| `entities` | `session`, `form-schema`, `calc-result`, `user`                                                                                                                                                      |
| `shared`   | `ui` (Banner, Button, Card, CenteredPage, ComparisonBars, DataTable, Dropdown, Logo, Modal, PasswordField, PriceRange, SectionAccordion, Tabs, TextField, ThemeButton, Vsep), `api`, `lib`, `assets` |

Страницы подключаются через `React.lazy` и `Suspense` (запасной вариант: «Загрузка…», `role=status`); страница `ui-kit` попадает в сборку только в dev. Размеры чанков: входной около 241 кБ (77 кБ gzip), раньше один чанк 655 кБ.

## Запуск

```sh
yarn install
yarn dev          # сервер разработки
yarn build        # tsc -b && vite build
yarn preview
```

## Проверки

```sh
yarn typecheck && yarn lint && yarn format:check && yarn test && yarn build
```

| Скрипт                   | Что делает                                                                       |
| ------------------------ | -------------------------------------------------------------------------------- |
| `typecheck`              | `tsc -b` (TypeScript 7)                                                          |
| `lint`                   | `oxlint` (типовые правила через `oxlint-tsgolint`) и `steiger src` (границы FSD) |
| `format`, `format:check` | `oxfmt`                                                                          |
| `test`                   | vitest (jsdom, MSW), без покрытия                                                |
| `test:cov`               | то же с покрытием v8: строки 80 % всего, 90 % для `src/shared/ui` и `shared/lib` |
| `api:gen`                | генерация клиента из снимка OpenAPI шлюза в `src/shared/api/generated`           |
| `e2e`                    | Playwright (против поднятого стека) и проверки доступности axe                   |

## Сквозные тесты (Playwright)

Набор `e2e/` идёт против поднятого стека (nginx на :3000 проксирует `/api` на шлюз). Данные берутся только из переменных окружения; без `E2E_BASE_URL` все тесты пропускаются.

```sh
yarn playwright install chromium   # один раз, около 150 МБ в кэш Playwright
export E2E_BASE_URL=http://localhost:3000
export E2E_USER_EMAIL=... E2E_USER_PASSWORD=...     # обычный пользователь
export E2E_ADMIN_EMAIL=... E2E_ADMIN_PASSWORD=...   # администратор
yarn e2e
```

Проверки доступности (`e2e/a11y*.spec.ts`, `@axe-core/playwright` 4.14.0): страница входа, калькулятор на компьютере и телефоне (раздел открыт, результат виден), администрирование с модальным окном сброса пароля, страница «Нет доступа». Падение при нарушениях уровня critical и serious. Единственное исключение: контраст светлого акцента `#0097d8` на белом (3,27:1) для акцентных ссылок и выбранной вкладки; это решение владельца (дизайн-токены не менять).

Проекты: `desktop` (1280x800) и `mobile` (390x844, только `phone.spec.ts`). Тест администрирования создаёт пользователя `e2e-<время>@example.com` и оставляет его отключённым (удаления нет). Каждый тест собирает `securitypolicyviolation` и ошибки консоли и падает при их наличии. Артефакты: `test-results/`, `playwright-report/` (оба в `.gitignore`).

Алиас `@/` указывает на `src/`.

Границы FSD: oxlint `no-restricted-imports` запрещает `@/*/*/{ui,model,api,lib}/*` (только `index.ts` слайса), steiger (`@feature-sliced/steiger-plugin` 0.8.0, `recommended`) ловит импорт вверх по слоям, перекрёстный импорт слайсов и обход публичного API. Проверено 2026-10-26 временной фикстурой (глубокий импорт, импорт `entities` -> `features`, перекрёстный импорт): `yarn lint` падал, после удаления фикстуры зелёный.

## Правила линта и форматирования

Запуск: `yarn lint` (oxlint с типами + steiger), `yarn format` (исправить), `yarn format:check` (проверка).

| Группа правил                                                                         | Что требует                                                                                                   | Зачем                           |
| ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- | ------------------------------- |
| FSD-границы (`no-restricted-imports`, overrides по слоям)                             | импорт только вниз по слоям и только через `index.ts` слайса                                                  | изоляция слайсов                |
| Хранилище и сеть (`no-restricted-globals`)                                            | нет прямых `localStorage`/`sessionStorage`/`fetch`; исключения: `shared/lib/safe-storage.ts`, `shared/api/**` | единая безопасная точка доступа |
| a11y (`jsx-a11y`)                                                                     | alt, label, клавиатура, семантические теги                                                                    | доступность                     |
| Асинхронность (`typescript/no-floating-promises`, `no-misused-promises`, `promise/*`) | промисы ожидаются, `await` вместо `.then`                                                                     | нет потерянных ошибок           |
| Сложность                                                                             | `max-lines` 300, `complexity` 15, `max-depth` 4, `max-params` 4, без вложенных тернарных                      | читаемость                      |
| Типы                                                                                  | `import type`, без `any`, `!` и небезопасных `as`, `Array<T>` для сложных типов                               | надёжность типов                |
| Экспорты                                                                              | без `export default` (кроме `*.config.ts`)                                                                    | единые имена                    |
| Имена файлов (`unicorn/filename-case`)                                                | PascalCase для компонентов, kebab-case для остального                                                         | единообразие                    |
| Сортировка импортов (oxfmt `sortImports`)                                             | группы: побочные, внешние, `@/`, относительные                                                                | предсказуемый порядок           |
| Классы Tailwind (oxfmt `sortTailwindcss`)                                             | порядок по `src/app/styles/index.css`, в `cn`/`clsx`                                                          | стабильные диффы                |

Исключение добавляется в `overrides` файла `.oxlintrc.json` с узким `files` и причиной в описании коммита и в этом разделе. Сейчас: `src/shared/ui/Dropdown/**` (ARIA-listbox на `ul`/`li` намеренный, покрыт тестами), `src/shared/ui/Button/Button.tsx` (`type` пробрасывается из props с дефолтом `button`), тесты (`prefer-tag-over-role` для проверки `role`, лимиты вложенности и размера).

## Версии

Все версии пинуются точно (без `^` и `~`). Основные:

| Пакет                                      | Версия                    |
| ------------------------------------------ | ------------------------- |
| react, react-dom                           | 19.3.1                    |
| vite, `@vitejs/plugin-react`               | 8.3.5, 6.1.2              |
| tailwindcss, `@tailwindcss/vite`           | 4.3.3                     |
| typescript                                 | 7.0.2                     |
| motion                                     | 14.6.0                    |
| react-router                               | 8.5.0                     |
| `@tanstack/react-query`, zustand           | 5.104.5, 5.0.16           |
| react-hook-form, zod                       | 7.91.0, 4.6.7             |
| vitest, jsdom, msw                         | 5.0.5, 30.1.3, 3.0.3      |
| `@playwright/test`, `@axe-core/playwright` | 1.64.1, 4.14.0            |
| oxlint, oxfmt, steiger                     | 1.89.0, 0.74.0, 0.8.0     |
| `@hey-api/openapi-ts`                      | 0.0.0-next-20260930190945 |

Подробности: Перепроверены `npm view` 2026-10-26; все совпали со спецификацией §2, кроме:

- `@tanstack/react-query`: в спецификации 5.105.0, установлен **5.104.5**. Версия 5.105.0 опубликована менее суток назад, и Yarn блокирует её (`npmMinimalAgeGate` 1440 минут). Поднять до 5.105.0, когда пройдут сутки.
- Не было в таблице, но нужны: `@axe-core/playwright` 4.14.0, `@testing-library/jest-dom` 7.0.1, `@testing-library/dom` 10.4.2 (peer у `@testing-library/react`), `@types/node` 26.6.5 (решение владельца, Node 26).

## heyapi: пин на `next`

`@hey-api/openapi-ts@0.99.0` (стабильный) падает с `typescript@7`: `Cannot read properties of undefined (reading 'AnyKeyword')`, потому что использует JS-API компилятора, которого в TS 7 нет. Сборка `0.0.0-next-20260930190945` работает с TS 7.0.2, результат проходит `tsc` 7. Вернуться на стабильную ветку можно, когда её релиз заявит поддержку TS 7; после смены проверить `yarn api:gen && yarn typecheck`.

## Клиент API: воспроизводимость генерации

`yarn api:gen` читает `../backend/services/gateway/tests/snapshots/openapi.json` и пишет `src/shared/api/generated` (плагины `@hey-api/typescript`, `@hey-api/sdk`, `@hey-api/client-fetch`, `@tanstack/react-query`). Сгенерированный код коммитится, исключён из oxlint, oxfmt и steiger, но проверяется `tsc`. Шаг «нет diff»: `yarn api:gen && git status --short src/shared/api/generated` не должен ничего показывать.

## Режим Yarn: `nodeLinker: node-modules` (не Plug'n'Play)

Заготовка была на Plug'n'Play. Проверка под PnP:

| Инструмент                                | PnP                                                                                                                                                          |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `tsc` 7.0.2                               | не находит ни одного пакета (`Cannot find module 'react'`, `Cannot find type definition file for 'vite/client'`): нативный TS 7 ищет только в `node_modules` |
| oxlint + `oxlint-tsgolint`                | те же ошибки `tsconfig-error` (tsgolint использует тот же резолвер)                                                                                          |
| vitest                                    | работает, но Vite предупреждает, что PnP не поддерживается                                                                                                   |
| oxfmt, steiger, heyapi `next`, Playwright | работают                                                                                                                                                     |

Причина переключения: нативный TypeScript 7 не поддерживает PnP, поэтому `typecheck` и типовые правила линтера невозможны. В `.yarnrc.yml` стоит `nodeLinker: node-modules`. Вернуться на PnP можно только когда TS 7 научится его резолвить.

В git: `package.json`, `yarn.lock`, `.yarnrc.yml`, `.yarn/releases`. Не попадают: `node_modules`, `.yarn/*` кроме `releases`, `.pnp.*`, `dist`, `coverage`.

## Прочее

- Движение: `MotionConfig reducedMotion="user"` на корне, одна кривая `EASE_OUT` в `shared/lib`, появление результата на CSS (200 мс, сдвиг 6 px); перехода между маршрутами нет намеренно. При `prefers-reduced-motion` анимации отключаются.
- `exactOptionalPropertyTypes` выключен: сгенерированный heyapi код не проходит с ним (`string | undefined` не присваивается `string`). Остальной `strict` и `noUncheckedIndexedAccess` включены.
- `test:cov` не входит в общий набор проверок; пороги 80 % (всё) и 90 % (`shared/ui`, `shared/lib`) в `vitest.config.ts`.

## Docker

Образ: сборка на `node:26.12-alpine` (`yarn install --immutable`, `yarn build`), затем `nginxinc/nginx-unprivileged:1.31.7-alpine` (mainline, порт 8080, не root, корневая ФС только для чтения, `/tmp` в tmpfs). Без `.env`, секретов и source maps.

```sh
cd backend && docker compose up -d --build frontend   # http://localhost:3000
```

`nginx.conf`: SPA-фолбэк на `index.html` (`no-store`), `/assets/` с `immutable` на год, `/api/` проксируется на `gateway:8080` (cookie refresh-токена проходит как есть, тот же origin, CORS не нужен), `/healthz` для healthcheck. `/docs` и `/openapi.json` через фронтенд не проксируются (отдаётся SPA). Заголовки безопасности (CSP и др.) лежат в `security-headers.conf`. `Strict-Transport-Security` задаёт TLS-терминатор в продакшене (в файле закомментирован).

## Переменные окружения

| Переменная                                                                                     | Где                    | Назначение                                                                             |
| ---------------------------------------------------------------------------------------------- | ---------------------- | -------------------------------------------------------------------------------------- |
| `VITE_API_URL`                                                                                 | сборка (необязательна) | базовый адрес API; по умолчанию пусто, то есть тот же origin (nginx проксирует `/api`) |
| `E2E_BASE_URL`, `E2E_USER_EMAIL`, `E2E_USER_PASSWORD`, `E2E_ADMIN_EMAIL`, `E2E_ADMIN_PASSWORD` | `yarn e2e`             | адрес стека и учётные данные для сквозных тестов; без них тесты пропускаются           |

Секреты и `.env` в образ и в git не попадают.

## Известные ограничения (спецификация §6.1)

- Роли, управление пользователями и закрытая регистрация реализованы в рамках проекта (§12).
- «Матрица применения ПАТ»: API и содержимого нет, кнопка ведёт на страницу-заглушку «Раздел в разработке».
- Единицы измерения показателей в справочнике не заданы, подписи единиц не выводятся (открытый вопрос к владельцу).
- Подпись `lcc_d` («СЖЦ дисконтированная») взята по ключу: допущение, сверить с листом «2. Модель».
- Серверного рендеринга нет: одностраничное приложение, отдаётся статикой.

## Открытые решения

- Цвет ошибки: токены `error` и `error-bg` добавлены в дизайн-систему (спецификация §5), контраст не ниже 4,9:1; ошибка всегда с иконкой и словами.
- Контраст светлого акцента `#0097d8` на белом 3,27:1 (акцентные ссылки, выбранная вкладка): решение владельца, токены не менять; в axe-проверках это единственное исключение.
- Размер интерактивных элементов: на компьютере кнопки по макету 36 px, на телефоне 44 px (`size="touch"`); кнопка показа пароля 36 px с областью нажатия 44 px. Показ пароля анимирован: глаз моргает и перечёркивается, а поле моргает тем же движением: «веко» цвета поля закрывается и открывается за 180 мс (scaleY 0, 1, 0), на середине моргания меняется тип поля; сгенерированный пароль раскрывается сам (повторная генерация повторяет только моргание поля), при «уменьшить движение» всё мгновенно.

## CSP и HSTS

CSP строгая: `script-src 'self'` без `unsafe-eval`. zod пробует `Function("")`, что вызывало нарушение на каждой загрузке; `z.config({ jitless: true })` в `src/app/zod-config.ts` отключает пробу (проверяет юнит-тест и `e2e/csp.spec.ts`). `Strict-Transport-Security` задаёт TLS-терминатор в продакшене (в `security-headers.conf` закомментирован).
