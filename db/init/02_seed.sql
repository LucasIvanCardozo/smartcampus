-- Demo data. All students use password: campus123
INSERT INTO settings (id, meal_price_cents, currency) VALUES (1, 450000, 'ARS');  -- $4.500,00

INSERT INTO students (dni, legajo, full_name, email, password_hash) VALUES
  ('40111222', 'L-1001', 'Ana Gómez',      'ana@campus.edu',    crypt('campus123', gen_salt('bf'))),
  ('41222333', 'L-1002', 'Bruno Pérez',    'bruno@campus.edu',  crypt('campus123', gen_salt('bf'))),
  ('42333444', 'L-1003', 'Carla Díaz',     'carla@campus.edu',  crypt('campus123', gen_salt('bf'))),
  ('43444555', 'L-1004', 'Diego Romero',   'diego@campus.edu',  crypt('campus123', gen_salt('bf'))),
  ('44555666', 'L-1005', 'Elena Sosa',     'elena@campus.edu',  crypt('campus123', gen_salt('bf')));

-- Wallets: Diego starts with insufficient balance to demo the error path.
INSERT INTO wallets (student_id, balance_cents)
SELECT id, CASE dni WHEN '43444555' THEN 100000 ELSE 2000000 END FROM students;

INSERT INTO wallet_movements (student_id, kind, amount_cents, balance_after_cents)
SELECT student_id, 'topup_simulated', balance_cents, balance_cents FROM wallets;

-- Elena's account is inactive to demo an identification error.
UPDATE students SET active = FALSE WHERE dni = '44555666';
