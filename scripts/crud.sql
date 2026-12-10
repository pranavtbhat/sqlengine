CREATE DATABASE IF NOT EXISTS crud;

USE crud;

CREATE TABLE IF NOT EXISTS 
employees (
    name    VARCHAR(32) NOT NULL,
    age INT NOT NULL,
    phone CHAR(12) 
);

INSERT INTO employees (name, age, phone)
VALUES
    ('E1', 32, '1990-01-21'),
    ('E2', 33, '1990-02-22'),
    ('E3', 34, '1990-03-23');


SHOW DATABASES;
SHOW TABLES;


SELECT * FROM employees;