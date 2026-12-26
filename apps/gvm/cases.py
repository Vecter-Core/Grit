import random

SEED = 20261226


def cases():
    examples = [
        "", "# hello\r\n push\t-7 # n\r\npush 3\ndiv\nprint", "push 1\npop",
        "push 3\nloop:\ndup\nprint\npush 1\nsub\ndup\njz end\njmp loop\nend:",
        "call f\nprint\njmp e\nf:\ncall g\ndup\nmul\nret\ng:\npush 5\nret\ne:",
        "push 7\npush 0\njz p\npush 1\np:\npop\nprint",
        "jmp e\njmp missing\ne:", "a:\na:", "bad name:", "jmp 1", "jmp",
        "push", "push 1 2", "pop x", "nope", "push 9223372036854775808",
        "push -9223372036854775808\npush -1\ndiv", "push 2\npush 0\ndiv",
        "push 9223372036854775807\npush 1\nadd", "push -9223372036854775808\nprint",
        "push 1\nprint\nret", "dup", "jz e\ne:", "push 1\nsub",
        "l:\npush 7\n# gap\npop\njmp l", "l:\ncall l",
    ]
    return [(str(i), {"x": s.encode()}, [["x"], ["x", "--raw"]])
            for i, s in enumerate(examples)] + [("missing", {}, ["x"]), ("usage", {}, [])]


def random_inputs():
    rng = random.Random(SEED)
    pick = rng.choice
    for i in range(2000):
        n = rng.randint(-100000, 100000)
        lines = [f"push {n}", "push 0", "pop"]
        for _ in range(rng.randrange(1, 9)):
            lines += [pick(["dup", f"push {rng.randint(-20, 20)}"]),
                      pick(["add", "sub", "mul", "div"])]
        lines += ["dup", "print"]
        mode = i % 5
        if mode == 0:
            lines += [f"push {rng.randrange(2)}", "jz p", "push 1", "p:", "pop", "print"]
        elif mode == 1:
            lines += ["call f", "print", "jmp e", "ret", "f:", "push 3", "mul", "ret", "e:"]
        elif mode == 2:
            lines += [f"push {rng.randint(1, 20)}", "l:", "push 1", "sub", "dup",
                      "jz done", "jmp l", "done:", "pop", "print"]
        elif mode == 3:
            lines += [pick(["ret", "jmp absent", "pop", "push -1", "add", "print",
                            "push 0", "dup", "mul", "call e"]) for _ in range(6)]
            lines += ["e:", "print"]
        else:
            lines += ["push 9223372036854775807", pick(["mul", "sub", "add", "div"]), "print"]
        yield "\n".join(lines).encode()
