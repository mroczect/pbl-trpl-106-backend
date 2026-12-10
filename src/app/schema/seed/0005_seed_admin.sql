INSERT IGNORE INTO `users` (
    `email`,
    `password_hash`,
    `name`,
    `role`,
    `status`,
    `created_at`,
    `updated_at`
) VALUES (
    'admin@galonku.com',
    '$argon2id$v=19$m=19456,t=2,p=1$NRJnBQhGWwSDSahcZfh4eg$QX40fVVNErY3r6SrHwo89Y5NRET7lm2y5XTSKIP97Gk',
    'Super Admin',
    'admin',
    'active',
    NOW(),
    NOW()
);
