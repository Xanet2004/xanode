"""Synthetic sqlite-vec portability and partition-filtering probe."""
import sqlite3

import sqlite_vec


def main():
    connection = sqlite3.connect(":memory:")
    connection.enable_load_extension(True)
    sqlite_vec.load(connection)
    connection.enable_load_extension(False)
    print(connection.execute("SELECT vec_version()").fetchone()[0])
    connection.execute("CREATE VIRTUAL TABLE vectors USING vec0(scope TEXT PARTITION KEY, embedding FLOAT[3])")
    connection.executemany("INSERT INTO vectors(scope,embedding) VALUES (?,?)", [("public", "[1,0,0]"), ("private", "[1,0,0]")])
    for scope in ("public", "private"):
        rows = connection.execute("SELECT scope FROM vectors WHERE embedding MATCH ? AND k=1 AND scope=?", ("[1,0,0]", scope)).fetchall()
        assert rows == [(scope,)], rows
    print("Scoped KNN probe passed")


if __name__ == "__main__":
    main()
