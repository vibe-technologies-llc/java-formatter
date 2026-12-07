def read(String relative) {
    new File(basedir, relative).getText('UTF-8')
}

def log = read('build.log')

assert log.contains('Some files are not formatted:')
assert log.contains('Would reformat: src/main/java/demo/App.java')
assert log.contains('Run mvn java-formatter:format to format them.')
assert read('src/main/java/demo/App.java') == """package demo;
public class App{public static void main(String[] args){int x=1;System.out.println(x);}}
"""
