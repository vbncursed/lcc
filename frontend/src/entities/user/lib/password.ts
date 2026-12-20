export const MIN_PASSWORD_LENGTH = 8
export const PASSWORD_TOO_SHORT = `Пароль не короче ${MIN_PASSWORD_LENGTH} символов`

export const isValidPassword = (password: string) => password.length >= MIN_PASSWORD_LENGTH
