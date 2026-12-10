CREATE DATABASE IF NOT EXISTS northwind;

USE northwind;

CREATE TABLE categories (
    category_id   INT PRIMARY KEY,
    category_name VARCHAR(50) NOT NULL UNIQUE,
    description   TEXT
);

CREATE TABLE suppliers (
    supplier_id   INT PRIMARY KEY,
    company_name  VARCHAR(100) NOT NULL,
    contact_name  VARCHAR(100),
    city          VARCHAR(50),
    country       VARCHAR(50) NOT NULL,
    phone         VARCHAR(30)
);

CREATE TABLE products (
    product_id     INT PRIMARY KEY,
    product_name   VARCHAR(100) NOT NULL,
    supplier_id    INT NOT NULL,
    category_id    INT NOT NULL,
    unit_price     DECIMAL(10, 2) NOT NULL CHECK (unit_price >= 0),
    units_in_stock INT NOT NULL DEFAULT 0 CHECK (units_in_stock >= 0),
    reorder_level  INT NOT NULL DEFAULT 0 CHECK (reorder_level >= 0),
    discontinued   BOOLEAN NOT NULL DEFAULT FALSE,
    FOREIGN KEY (supplier_id) REFERENCES suppliers(supplier_id),
    FOREIGN KEY (category_id) REFERENCES categories(category_id)
);

CREATE TABLE customers (
    customer_id   INT PRIMARY KEY,
    company_name  VARCHAR(100) NOT NULL,
    contact_name  VARCHAR(100),
    city          VARCHAR(50),
    country       VARCHAR(50) NOT NULL,
    created_at    DATE NOT NULL
);

CREATE TABLE employees (
    employee_id   INT PRIMARY KEY,
    first_name    VARCHAR(50) NOT NULL,
    last_name     VARCHAR(50) NOT NULL,
    title         VARCHAR(100),
    hire_date     DATE NOT NULL,
    city          VARCHAR(50),
    country       VARCHAR(50),
    reports_to    INT,
    FOREIGN KEY (reports_to) REFERENCES employees(employee_id)
);

CREATE TABLE shippers (
    shipper_id    INT PRIMARY KEY,
    company_name  VARCHAR(100) NOT NULL,
    phone         VARCHAR(30)
);

CREATE TABLE orders (
    order_id      INT PRIMARY KEY,
    customer_id   INT NOT NULL,
    employee_id   INT NOT NULL,
    shipper_id    INT,
    order_date    DATE NOT NULL,
    required_date DATE NOT NULL,
    shipped_date  DATE,
    freight       DECIMAL(10, 2) NOT NULL DEFAULT 0.00 CHECK (freight >= 0),
    ship_country  VARCHAR(50) NOT NULL,
    FOREIGN KEY (customer_id) REFERENCES customers(customer_id),
    FOREIGN KEY (employee_id) REFERENCES employees(employee_id),
    FOREIGN KEY (shipper_id)  REFERENCES shippers(shipper_id)
);

CREATE TABLE order_items (
    order_id      INT NOT NULL,
    product_id    INT NOT NULL,
    unit_price    DECIMAL(10, 2) NOT NULL CHECK (unit_price >= 0),
    quantity      INT NOT NULL CHECK (quantity > 0),
    discount      DECIMAL(4, 2) NOT NULL DEFAULT 0.00 CHECK (discount >= 0 AND discount <= 1),
    PRIMARY KEY (order_id, product_id),
    FOREIGN KEY (order_id)   REFERENCES orders(order_id) ON DELETE CASCADE,
    FOREIGN KEY (product_id) REFERENCES products(product_id)
);
