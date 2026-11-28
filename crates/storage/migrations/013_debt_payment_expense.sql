-- Трата, созданная оплатой строки графика: расход в статье долга.
ALTER TABLE debt_payments ADD COLUMN transaction_id INTEGER REFERENCES transactions(id);
