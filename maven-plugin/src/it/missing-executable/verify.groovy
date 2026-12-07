def read(String relative) {
    new File(basedir, relative).getText('UTF-8')
}

def log = read('build.log')

def cargoHome = new File(basedir, 'cargo/bin/java-formatter-missing').path

assert log.contains("java-formatter was not found as 'java-formatter-missing'. Looked in:")
assert log.contains(cargoHome)
assert log.contains('cargo install')
assert read('src/main/java/demo/App.java') == """package demo;
public class App{public static void main(String[] args){int x=1;System.out.println(x);}}
"""
