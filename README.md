# LCC — калькулятор стоимости жизненного цикла

Веб-приложение сравнивает стоимость жизненного цикла трубопроводов из гибких полимерных и стальных труб.
Пользователь задаёт регион строительства, тип местности, уровень цен и параметры объекта.
Калькулятор показывает капитальные и эксплуатационные затраты и выгружает расчёт в Excel.
Матрица применения полимерных армированных труб доступна на странице `/matrix`.

Фронтенд написан на React и TypeScript. Бэкенд на Rust предоставляет HTTP API через шлюз и использует
gRPC для связи между сервисами, PostgreSQL для хранения данных и Redis для сессий.

## Локальный запуск

Понадобятся Docker с Compose и OpenSSL. Из корня репозитория выполните:

```sh
cd backend
./scripts/gen-env.sh
docker compose up -d --build
```

Скрипт создаёт `backend/.env` при первом запуске. Данные первого администратора находятся в переменных
`ADMIN_EMAIL` и `ADMIN_PASSWORD` этого файла.

- Приложение открывается на [localhost:3000](http://localhost:3000).
- Документация API доступна на [localhost:8080/docs](http://localhost:8080/docs).

## Импорт данных

Для расчёта нужна исходная книга СЖЦ, для страницы матрицы — отдельная книга. Храните книги, результаты
выгрузок и `.env` локально. Из папки `backend` пересоберите импортёры и передайте абсолютные пути:

```sh
export IMPORT_XLSX=/absolute/path/model.xlsx
export MATRIX_XLSX=/absolute/path/matrix.xlsx
docker compose --profile import build catalog-import matrix-import
docker compose --profile import run --rm catalog-import
docker compose --profile import run --rm matrix-import
```

## Разработка

- [Бэкенд](backend/README.md) — сервисы, API и детали импорта.
- [Фронтенд](frontend/README.md) — структура, запуск и проверки.
