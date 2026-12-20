FROM node:26.13.1-alpine AS build
WORKDIR /app
COPY package.json yarn.lock .yarnrc.yml ./
COPY .yarn/releases .yarn/releases
RUN node .yarn/releases/yarn-4.18.1.cjs install --immutable
COPY . .
RUN node .yarn/releases/yarn-4.18.1.cjs build

# 1.31 is the current nginx mainline; the unprivileged image runs as uid 101 on 8080.
FROM nginx/nginx-unprivileged:1.31.10-alpine
COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY security-headers.conf /etc/nginx/security-headers.conf
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=3s --start-period=3s --retries=5 \
  CMD wget -q -O /dev/null http://127.0.0.1:8080/healthz || exit 1
