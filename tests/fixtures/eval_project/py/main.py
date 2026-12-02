from util import helper, format_value


class Service:
    def run(self, x):
        return self.step(x)

    def step(self, x):
        return helper(x)


def main():
    svc = Service()
    print(format_value(svc.run(1)))
    return helper(2)
